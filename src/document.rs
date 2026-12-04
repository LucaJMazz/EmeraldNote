//! The document (what is on the page) and its undo history.
//!
//! A page holds *items*: pen strokes, text boxes and shapes, in the order they
//! were added (later items sit on top). Undo works with snapshots of the list
//! of items. Each item is behind an `Arc` (a shared, read-only pointer), so a
//! snapshot copies only the list of pointers, not the pen data or the text.
//!
//! For saving to disk we use separate "serializable" types (see `storage.rs`)
//! that don't use `Arc`, because serde can't serialize `Arc` directly.

use std::sync::Arc;
use uuid::Uuid;

use eframe::egui::{Context, Pos2, Rect};

use crate::image_item::Image;
use crate::ink::Stroke;
use crate::shape::Shape;
use crate::text::TextBox;

/// One thing on the page.
#[derive(Clone, serde::Serialize, serde::Deserialize)]
pub enum Item {
    Stroke(Stroke),
    Text(TextBox),
    Shape(Shape),
    Image(Image),
}

impl Item {
    /// The smallest page-space rectangle that contains the item.
    pub fn bounds(&self, ctx: &Context) -> Rect {
        match self {
            Item::Stroke(stroke) => stroke.bounds(),
            Item::Text(text) => text.bounds(ctx),
            Item::Shape(shape) => shape.outline_bounds(),
            Item::Image(image) => image.aabb(),
        }
    }

    /// Is `world` close enough to count as touching this item?
    pub fn hit(&self, ctx: &Context, world: Pos2, tolerance: f32) -> bool {
        match self {
            Item::Stroke(stroke) => stroke.hit(world, tolerance),
            // A text box is a solid block: anywhere inside it counts.
            Item::Text(text) => text.bounds(ctx).expand(tolerance).contains(world),
            Item::Shape(shape) => shape.hit(world, tolerance),
            Item::Image(image) => image.hit(world, tolerance),
        }
    }

    /// Text boxes cannot be rotated in this version, so the rotate knob is
    /// only offered for ink, shapes, and images.
    pub fn can_rotate(&self) -> bool {
        matches!(self, Item::Stroke(_) | Item::Shape(_) | Item::Image(_))
    }

    /// Get the unique ID of this item.
    pub fn id(&self) -> uuid::Uuid {
        match self {
            Item::Stroke(s) => s.id,
            Item::Text(t) => t.id,
            Item::Shape(s) => s.id,
            Item::Image(i) => i.id,
        }
    }
}

#[derive(Clone, Default)]
pub struct Document {
    pub items: Vec<Arc<Item>>,
}

impl Document {
    /// Convert to a serializable form (plain Vec, no Arc).
    pub fn to_serializable(&self) -> SerializableDocument {
        SerializableDocument {
            items: self.items.iter().map(|arc| (**arc).clone()).collect(),
        }
    }

    /// Create a Document from a serializable form.
    pub fn from_serializable(s: SerializableDocument) -> Self {
        Self {
            items: s
                .items
                .into_iter()
                .map(|mut item| {
                    // Old pages rotated images around their top-left corner.
                    // Convert those rotated images to the explicit transform
                    // so they keep their saved appearance under the new,
                    // centre-based model.
                    if let Item::Image(image) = &mut item {
                        image.migrate_legacy_rotation();
                    }
                    Arc::new(item)
                })
                .collect(),
        }
    }
}

/// Serializable version of Document (no Arc).
#[derive(Clone, serde::Serialize, serde::Deserialize)]
pub struct SerializableDocument {
    pub items: Vec<Item>,
}

pub struct History {
    /// States from before each change, newest last.
    past: Vec<Document>,
    /// States we undid, so they can be redone.
    future: Vec<Document>,
    limit: usize,
}

impl History {
    pub fn new(limit: usize) -> Self {
        Self {
            past: Vec::new(),
            future: Vec::new(),
            limit,
        }
    }

    /// Call this *before* changing the document, passing the current state.
    pub fn record(&mut self, before: Document) {
        self.past.push(before);
        if self.past.len() > self.limit {
            // Forget the oldest state.
            self.past.remove(0);
        }
        // A new change makes the redo branch meaningless.
        self.future.clear();
    }

    /// Forget the newest snapshot. Used when a change turns out to cancel
    /// itself out, such as a text box that was typed and then emptied.
    pub fn discard_last(&mut self) {
        self.past.pop();
    }

    pub fn undo(&mut self, current: Document) -> Option<Document> {
        let previous = self.past.pop()?;
        self.future.push(current);
        Some(previous)
    }

    pub fn redo(&mut self, current: Document) -> Option<Document> {
        let next = self.future.pop()?;
        self.past.push(current);
        Some(next)
    }

    pub fn can_undo(&self) -> bool {
        !self.past.is_empty()
    }

    pub fn can_redo(&self) -> bool {
        !self.future.is_empty()
    }
}
