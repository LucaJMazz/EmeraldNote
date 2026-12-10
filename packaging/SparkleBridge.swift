// Sparkle bridge for Emerald Note.
//
// This file is compiled by `scripts/package-macos.sh` into
// `Emerald Note.app/Contents/Frameworks/libEmeraldSparkle.dylib`, linked against
// the official Sparkle.framework. The Rust side loads that dylib at launch and
// calls `emerald_sparkle_start`.
//
// All configuration (feed URL, EdDSA public key, version, automatic-check
// preference) comes from the app's Info.plist, so nothing secret is compiled
// into this bridge. Sparkle verifies the EdDSA signature on the downloaded
// archive and never installs an update without the user's consent.

import AppKit
import Foundation
import Sparkle

/// C callback from the bridge into Rust. It receives a short status line and
/// does not take ownership of the pointer.
public typealias EmeraldStatusCallback = @convention(c) (UnsafePointer<CChar>?) -> Void

private var statusCallback: EmeraldStatusCallback?

private func report(_ status: String) {
    guard let callback = statusCallback else {
        return
    }
    status.withCString { pointer in
        callback(pointer)
    }
}

/// Returns the reason Sparkle attached to a "no update found" result.
private func noUpdateReason(_ error: NSError) -> SPUNoUpdateFoundReason? {
    guard let raw = error.userInfo[SPUNoUpdateFoundReasonKey] as? NSNumber else {
        return nil
    }
    return SPUNoUpdateFoundReason(rawValue: raw.int32Value)
}

/// Receives Sparkle callbacks, logs them, and forwards a short result to Rust.
/// The standard user driver still shows Sparkle's own window for the user.
private final class EmeraldUpdaterDelegate: NSObject, SPUUpdaterDelegate {
    /// True once this cycle has reported a result, so the final callback does
    /// not overwrite "update available" with "up to date".
    private var cycleResultReported = false

    func beginNewCycle() {
        cycleResultReported = false
    }

    private func reportResult(_ status: String) {
        cycleResultReported = true
        report(status)
    }

    func updater(_ updater: SPUUpdater, didFindValidUpdate item: SUAppcastItem) {
        NSLog("EmeraldNote: update available (%@)", item.displayVersionString)
        reportResult("update|\(item.displayVersionString)")
    }

    func updaterDidNotFindUpdate(_ updater: SPUUpdater, error: Error) {
        // A network or appcast failure is not fatal: the editor keeps working
        // and Sparkle retries on its normal schedule.
        let nsError = error as NSError
        NSLog("EmeraldNote: no update found: %@", nsError.localizedDescription)

        switch noUpdateReason(nsError) {
        case .onLatestVersion, .onNewerThanLatestVersion:
            reportResult("current")
        case .systemIsTooOld, .systemIsTooNew, .hardwareDoesNotSupportARM64:
            reportResult("incompatible")
        default:
            // SUNoUpdateError means the feed was read successfully and simply
            // had nothing newer. Anything else is a network or feed failure.
            if nsError.domain == SUSparkleErrorDomain && nsError.code == 1001 {
                reportResult("current")
            } else {
                reportResult("error")
            }
        }
    }

    func updater(_ updater: SPUUpdater, didAbortWithError error: Error) {
        let nsError = error as NSError
        NSLog("EmeraldNote: updater aborted: %@", nsError.localizedDescription)

        // Sparkle also reports the normal "no update" result through this
        // callback. Do not turn that into a failure.
        switch noUpdateReason(nsError) {
        case .onLatestVersion, .onNewerThanLatestVersion:
            reportResult("current")
        case .systemIsTooOld, .systemIsTooNew, .hardwareDoesNotSupportARM64:
            reportResult("incompatible")
        default:
            if nsError.domain == SUSparkleErrorDomain && nsError.code == 1001 {
                reportResult("current")
            } else {
                reportResult("error")
            }
        }
    }

    func updater(
        _ updater: SPUUpdater,
        didFinishUpdateCycleFor updateCheck: SPUUpdateCheck,
        error: Error?
    ) {
        // This is the one callback Sparkle guarantees at the end of a cycle.
        // If no more specific callback arrived, report a clear result here.
        if !cycleResultReported {
            if let error = error {
                NSLog("EmeraldNote: update cycle failed: %@", error.localizedDescription)
                report("error")
            } else {
                report("current")
            }
        }
        cycleResultReported = false
    }
}

// Sparkle's controller and delegates are main-thread objects, and the delegate
// is weakly referenced, so both are retained here for the app's lifetime.
private var updaterController: SPUStandardUpdaterController?
private var updaterDelegate: EmeraldUpdaterDelegate?

/// Register the Rust status callback. Called before `emerald_sparkle_start`.
@_cdecl("emerald_sparkle_set_status_callback")
public func emerald_sparkle_set_status_callback(_ callback: EmeraldStatusCallback?) {
    statusCallback = callback
}

/// Entry point called from Rust through `dlsym`.
@_cdecl("emerald_sparkle_start")
public func emerald_sparkle_start() {
    let startOnMainThread = {
        if updaterController != nil {
            return
        }

        let delegate = EmeraldUpdaterDelegate()
        let controller = SPUStandardUpdaterController(
            startingUpdater: false,
            updaterDelegate: delegate,
            userDriverDelegate: nil
        )

        // Background checks only; never download or install without consent.
        controller.updater.automaticallyChecksForUpdates = true
        controller.updater.automaticallyDownloadsUpdates = false

        updaterDelegate = delegate
        updaterController = controller

        controller.startUpdater()

        // Also check once at launch so a fresh install notices updates
        // promptly instead of waiting for the first scheduled interval. This is
        // a background check; it never downloads or installs without consent.
        if controller.updater.automaticallyChecksForUpdates {
            delegate.beginNewCycle()
            controller.updater.checkForUpdatesInBackground()
        }
    }

    if Thread.isMainThread {
        startOnMainThread()
    } else {
        DispatchQueue.main.async(execute: startOnMainThread)
    }
}

/// Run Sparkle's own user-initiated check. Called by the Settings button.
///
/// `checkForUpdates()` starts asynchronously: it shows Sparkle's standard
/// window and returns immediately, so the egui frame is never blocked.
@_cdecl("emerald_sparkle_check")
public func emerald_sparkle_check() {
    let checkOnMainThread = {
        report("checking")

        guard let controller = updaterController else {
            report("error")
            return
        }

        updaterDelegate?.beginNewCycle()

        // Bring the app forward so Sparkle's window is visible even when the
        // user clicked from a background window.
        NSApp.activate(ignoringOtherApps: true)
        NSLog("EmeraldNote: manual update check requested")
        controller.updater.checkForUpdates()
    }

    if Thread.isMainThread {
        checkOnMainThread()
    } else {
        DispatchQueue.main.async(execute: checkOnMainThread)
    }
}
