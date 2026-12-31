//! The layout of a row: the original and its translation side by side,
//! sharing the width, with their first lines level; or one above the other.

use gtk::subclass::prelude::*;
use gtk::{glib, graphene, gsk, prelude::*};
use std::cell::Cell;

/// Between the two sides.
pub const GAP: i32 = 24;

mod imp {
    use super::*;

    #[derive(Default)]
    pub struct Sides {
        pub share: Cell<f64>,
        pub stacked: Cell<bool>,
    }

    #[glib::object_subclass]
    impl ObjectSubclass for Sides {
        const NAME: &'static str = "DiptychSides";
        type Type = super::Sides;
        type ParentType = gtk::LayoutManager;
    }

    impl ObjectImpl for Sides {}

    impl Sides {
        /// The widths of both sides in this one.
        fn split(&self, width: i32) -> (i32, i32) {
            let room = (width - GAP).max(0);
            let first = (room as f64 * self.share.get()).round() as i32;
            (first, room - first)
        }
    }

    fn sides(widget: &gtk::Widget) -> Option<(gtk::Widget, gtk::Widget)> {
        Some((widget.first_child()?, widget.last_child()?))
    }

    /// The height of a side this wide, and how much of it is above its
    /// first baseline.
    fn height(side: &gtk::Widget, width: i32) -> (i32, i32) {
        let (_, height, _, baseline) = side.measure(gtk::Orientation::Vertical, width);
        (height, if baseline < 0 { height } else { baseline })
    }

    impl LayoutManagerImpl for Sides {
        fn request_mode(&self, _: &gtk::Widget) -> gtk::SizeRequestMode {
            gtk::SizeRequestMode::HeightForWidth
        }

        fn measure(&self, widget: &gtk::Widget, orientation: gtk::Orientation, for_size: i32) -> (i32, i32, i32, i32) {
            let Some((a, b)) = sides(widget) else { return (0, 0, -1, -1) };
            let stacked = self.stacked.get();
            if orientation == gtk::Orientation::Horizontal {
                let ((min_a, wide_a, ..), (min_b, wide_b, ..)) = (a.measure(orientation, -1), b.measure(orientation, -1));
                let share = self.share.get().clamp(0.05, 0.95);
                let both = |a: i32, b: i32| {
                    if stacked { a.max(b) } else { (a as f64 / share).max(b as f64 / (1.0 - share)).ceil() as i32 + GAP }
                };
                return (both(min_a, min_b), both(wide_a, wide_b), -1, -1);
            }
            let (width_a, width_b) = match for_size {
                ..0 => (-1, -1),
                width if stacked => (width, width),
                width => self.split(width),
            };
            let ((height_a, base_a), (height_b, base_b)) = (height(&a, width_a), height(&b, width_b));
            let (total, base) = if stacked {
                (height_a + height_b, base_a)
            } else {
                let base = base_a.max(base_b);
                (base + (height_a - base_a).max(height_b - base_b), base)
            };
            (total, total, base, base)
        }

        fn allocate(&self, widget: &gtk::Widget, width: i32, _: i32, _: i32) {
            let Some((a, b)) = sides(widget) else { return };
            let place = |side: &gtk::Widget, x: i32, y: i32, width: i32, height: i32| {
                let to = gsk::Transform::new().translate(&graphene::Point::new(x as f32, y as f32));
                side.allocate(width, height, -1, Some(to));
            };
            if self.stacked.get() {
                let (first, second) = (height(&a, width).0, height(&b, width).0);
                place(&a, 0, 0, width, first);
                place(&b, 0, first, width, second);
                return;
            }
            let (width_a, width_b) = self.split(width);
            let ((height_a, base_a), (height_b, base_b)) = (height(&a, width_a), height(&b, width_b));
            let base = base_a.max(base_b);
            place(&a, 0, base - base_a, width_a, height_a);
            place(&b, width_a + GAP, base - base_b, width_b, height_b);
        }
    }
}

glib::wrapper! {
    pub struct Sides(ObjectSubclass<imp::Sides>) @extends gtk::LayoutManager;
}

impl Sides {
    pub fn new() -> Self {
        glib::Object::new()
    }

    pub fn set(&self, share: f64, stacked: bool) {
        let imp = self.imp();
        if imp.share.replace(share) != share || imp.stacked.replace(stacked) != stacked {
            self.layout_changed();
        }
    }
}
