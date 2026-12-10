// Sparkle bridge for EmeraldNote.
//
// This file is compiled by `scripts/package-macos.sh` into
// `Emerald Note.app/Contents/Frameworks/libEmeraldSparkle.dylib`, linked against
// the official Sparkle.framework. The Rust side loads that dylib at launch and
// calls `emerald_sparkle_start`.
//
// All configuration (feed URL, EdDSA public key, version, automatic-check
// preference) comes from the app's Info.plist, so nothing secret is compiled
// into this bridge.

import Foundation
import Sparkle

/// Receives Sparkle callbacks and logs them. The standard user driver shows the
/// update UI only when an update is actually available, so checks stay quiet.
private final class EmeraldUpdaterDelegate: NSObject, SPUUpdaterDelegate {
    func updater(_ updater: SPUUpdater, didFindValidUpdate item: SUAppcastItem) {
        NSLog("EmeraldNote: update available (%@)", item.displayVersionString)
    }

    func updaterDidNotFindUpdate(_ updater: SPUUpdater, error: Error) {
        // A network or appcast failure is not fatal: the editor keeps working
        // and Sparkle retries on its normal schedule.
        NSLog("EmeraldNote: update check failed: %@", error.localizedDescription)
    }

    func updater(_ updater: SPUUpdater, didAbortWithError error: Error) {
        NSLog("EmeraldNote: updater aborted: %@", error.localizedDescription)
    }
}

// Sparkle's controller and delegates are main-thread objects, and the delegate
// is weakly referenced, so both are retained here for the app's lifetime.
private var updaterController: SPUStandardUpdaterController?
private var updaterDelegate: EmeraldUpdaterDelegate?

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
            controller.updater.checkForUpdatesInBackground()
        }
    }

    if Thread.isMainThread {
        startOnMainThread()
    } else {
        DispatchQueue.main.async(execute: startOnMainThread)
    }
}
