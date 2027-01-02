//! 描き直しの状態の表の、任意の操作の列と任意の長方形についての性質。

use proptest::prelude::*;
use sake_geom::{Point, Rect};
use sake_winapi::args::Hwnd;

use super::{Paint, Paints};

fn rect() -> impl Strategy<Value = Rect<i32>> {
    (-20_i32..20, -20_i32..20, 0_i32..30, 0_i32..30).prop_map(|(left, top, width, height)| Rect { left, top, right: left.saturating_add(width), bottom: top.saturating_add(height) })
}

proptest! {
    #[test]
    fn the_entries_follow_opening_and_closing(operations in prop::collection::vec((any::<bool>(), 1_u32..5), 0..40)) {
        let mut paints = Paints::default();
        let mut live = std::collections::BTreeSet::new();
        for (open, at) in operations {
            if open {
                paints.open(Hwnd(at));
                live.insert(at);
            } else {
                paints.close(Hwnd(at));
                live.remove(&at);
            }
            for other in 1..5 {
                prop_assert_eq!(paints.get(Hwnd(other)).is_some(), live.contains(&other));
                prop_assert_eq!(paints.get_mut(Hwnd(other)).is_some(), live.contains(&other));
            }
        }
    }

    #[test]
    fn uncovering_and_releasing_follow_the_client(client in rect(), uncovered in rect(), above in rect()) {
        let mut paint = Paint::default();
        paint.uncover(client, uncovered);
        let reached = !paint.update.is_empty();
        prop_assert_eq!(paint.erase, reached);
        let before = paint.update.clone();
        let inside = paint.update.bounds().is_none_or(|bounds| {
            let covered = super::local(above, Point { x: client.left, y: client.top });
            bounds.intersect(covered) == bounds
        });
        prop_assert_eq!(paint.release(client, above), inside);
        if inside {
            prop_assert!(paint.update.is_empty());
        } else {
            prop_assert_eq!(&paint.update, &before);
        }
        paint.renew(client);
        prop_assert!(paint.erase);
        let sake_geom::Size { width, height } = client.size();
        prop_assert_eq!(paint.update.is_empty(), width == 0 || height == 0);
    }
}
