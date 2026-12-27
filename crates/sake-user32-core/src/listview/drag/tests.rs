use proptest::prelude::*;
use sake_geom::Point;

use super::*;

/// 境の近くと端の混ざる差。
fn offset() -> impl Strategy<Value = i32> {
    prop_oneof![-6i32..=6, any::<i32>()]
}

fn grip() -> impl Strategy<Value = Grip> {
    (any::<bool>(), -100i32..100, -100i32..100, any::<bool>()).prop_map(|(left, x, y, draggable)| {
        Grip { button: if left { Button::Left } else { Button::Right }, at: Point { x, y }, draggable }
    })
}

proptest! {
    #[test]
    fn the_drag_starts_outside_the_half_open_square(x in -100i32..100, y in -100i32..100, dx in offset(), dy in offset()) {
        let to = Point { x: x.saturating_add(dx), y: y.saturating_add(dy) };
        let near = |delta: i64| (-4..4).contains(&delta);
        let inside = near(i64::from(to.x).saturating_sub(x.into())) && near(i64::from(to.y).saturating_sub(y.into()));
        prop_assert_eq!(drags(Point { x, y }, to), !inside);
    }

    #[test]
    fn the_wait_ends_only_on_a_release_cancel_or_drag(grip in grip(), message in prop_oneof![0x1f0u32..0x210, Just(0x1fu32), any::<u32>()], own in any::<bool>(), dx in offset(), dy in offset()) {
        let pt = Point { x: grip.at.x.saturating_add(dx), y: grip.at.y.saturating_add(dy) };
        let found = waiting(grip, Taken { message, own, pt });
        let other = match grip.button {
            Button::Left => 0x204,
            Button::Right => 0x201,
        };
        let released = own && [0x202, 0x205, other].contains(&message) || message == 0x1f;
        prop_assert_eq!(found == Waiting::Release, released);
        prop_assert_eq!(found == Waiting::Drag, message == 0x200 && grip.draggable && drags(grip.at, pt));
        let mouse = (0x200..=0x209).contains(&message);
        prop_assert_eq!(found == Waiting::Dispatch, !mouse && message != 0x1f);
    }
}
