//! 決まった入力と性質で確かめる。

use proptest::prelude::*;

proptest! {
    #[test]
    fn bitmaps_start_below_the_raster_position(x in -100i16..100, y in -100i16..100, left in -100i16..100, bottom in -100i16..100) {
        let bitmap = super::Bitmap { size: [1, 1], origin: [f32::from(left), f32::from(bottom)], step: [0.0; 2] };
        let bounds = crate::frame::Bounds { left: 0, right: 8, bottom: 0, top: 8 };
        let placed = bitmap.stamp([f32::from(x), f32::from(y)], bounds);
        let at = Point { x: i32::from(x).saturating_sub(i32::from(left)), y: i32::from(y).saturating_sub(i32::from(bottom)) };
        prop_assert_eq!(placed, crate::frame::draw::Stamp::plain(at, bounds));
    }
}

use super::*;
use crate::pixel::Amount;

#[test]
fn kept_images_answer_with_their_bytes() {
    let kept = Kept::new(Store::START, vec![Row { at: 4, bytes: vec![1, 2, 3, 4] }, Row { at: 12, bytes: vec![5, 6] }]);
    let bytes = |at, len| kept.bytes(&Piece { at, len, bit: 0 });
    assert_eq!((bytes(4, 4), bytes(6, 2), bytes(12, 2)), (&[1, 2, 3, 4][..], &[3, 4][..], &[5, 6][..]));
    assert_eq!((bytes(0, 1), bytes(7, 2), bytes(20, 1)), (&[][..], &[][..], &[][..]));
}

#[test]
fn some_orders_are_never_kept() {
    let size = Size { width: 1, height: 1, border: 0 };
    let load = |word| Order::LoadTexture(NewLevel { target: Target::Plane, word, level: 0, internal: 4, size }, [0x1908, 0x1401], None).is_immediate();
    assert_eq!((load(0xde1), load(0x8064), load(0)), (false, true, false));
    assert!(Order::Set(Command::Flush).is_immediate() && Order::Set(Command::PixelStore(0xcf5, Amount::integer(1))).is_immediate());
    for order in [Order::Set(Command::LoadIdentity), Order::End, Order::Batch(4, Vec::new()), Order::Call(1), Order::ListBase(1), Order::Raise(GlError::InvalidEnum), Order::Prioritize(vec![1], vec![0.5])] {
        assert!(!order.is_immediate());
    }
}

proptest::proptest! {
    #![proptest_config(proptest::prelude::ProptestConfig::with_cases(64))]
    /// glBegin と glEnd の間では、状態を変える呼び出しは変えずに誤りを残す。
    #[test]
    fn state_orders_keep_their_errors(base in proptest::prelude::any::<u32>(), inside in proptest::prelude::any::<bool>()) {
        let mut context = crate::context::Context::new(crate::format::Number::new(1).unwrap().format(), sake_geom::Size { width: 4, height: 4 });
        let mut shared = crate::shared::Shared::default();
        if inside {
            context.run(&mut shared, &crate::command::Command::Begin(0));
        }
        context.apply_order(&mut shared, &crate::order::Order::ListBase(base));
        proptest::prop_assert_eq!(context.groups.list_base == base, !inside || base == 0);
        context.apply_order(&mut shared, &crate::order::Order::Refuse(crate::error::GlError::InvalidValue));
        if inside {
            context.end().unwrap();
        }
        let kept = if inside { crate::error::GlError::InvalidOperation } else { crate::error::GlError::InvalidValue };
        proptest::prop_assert_eq!(context.ask_error(), Some(kept));
    }
}
