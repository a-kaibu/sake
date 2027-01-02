use proptest::prelude::*;

use super::{Pointee, Raw, Receiver, pointee, read_by_user32};

const WM_CREATE: u32 = 0x0001;
const WM_SETTEXT: u32 = 0x000C;
const WM_WINDOWPOSCHANGED: u32 = 0x0047;
const WM_UAHMEASUREMENUITEM: u32 = 0x0094;
const WM_THEMECHANGED: u32 = 0x031A;

proptest! {
    /// 形の変わる構造体は写し、中身を書くものと知らない番号は渡せず、値と 0 はそのまま。
    #[test]
    fn a_structure_that_changes_its_shape_is_copied(wparam in any::<u64>(), at in 1..=u64::from(u32::MAX)) {
        let of = |message, lparam| pointee(Receiver::Other, Raw { message, wparam, lparam });
        for message in [WM_CREATE, WM_WINDOWPOSCHANGED] {
            let Pointee::Copied(shape) = of(message, at) else { return Err(TestCaseError::fail("写さない")) };
            let wide = shape.wide_len().expect("型の表にある");
            let narrowed = shape.narrowed(&vec![0; wide]).expect("0 は収まる");
            prop_assert!(narrowed.len() < wide);
            let mut back = vec![0xAA; wide];
            prop_assert_eq!(shape.widened(&narrowed, &mut back), Ok(()));
            prop_assert_eq!(shape.narrowed(&back), Ok(narrowed));
        }
        prop_assert_eq!(of(WM_SETTEXT, at), Pointee::Same);
        prop_assert_eq!(of(WM_UAHMEASUREMENUITEM, at), Pointee::Unpassable);
        prop_assert_eq!(of(0x0400, at), Pointee::Unpassable);
        prop_assert_eq!(of(0x0400, 0), Pointee::Same);
        let shaped = |message| super::shape(Raw { message, wparam, lparam: at }).is_some();
        prop_assert!(shaped(WM_UAHMEASUREMENUITEM));
        prop_assert!(!shaped(WM_SETTEXT));
    }

    /// WM_THEMECHANGED の -1 は user32 が送る 32 ビットの語に読み、他の番号は変えない。
    #[test]
    fn the_theme_message_is_read_as_user32_sends_it(message in any::<u32>(), lparam in any::<u64>()) {
        let themed = read_by_user32(Raw { message: WM_THEMECHANGED, wparam: u64::MAX, lparam: 0x8000_0001 }).expect("user32 の形");
        prop_assert_eq!(themed, Raw { message: WM_THEMECHANGED, wparam: u64::from(u32::MAX), lparam: 0xFFFF_FFFF_8000_0001 });
        let raw = Raw { message: message & 0x2FF, wparam: u64::MAX, lparam };
        prop_assert_eq!(read_by_user32(raw), Ok(raw));
    }

    #[test]
    fn status_bars_read_their_own_numbers(message in 0x0400u32..0x0420, wparam in 0u64..8, lparam in 1u64..) {
        let raw = Raw { message, wparam, lparam };
        let listed = [0x0404, 0x0406, 0x0407, 0x040A, 0x040B, 0x040C, 0x040D, 0x040E].contains(&message);
        let expected = if listed { Pointee::Same } else { pointee(Receiver::Other, raw) };
        prop_assert_eq!(pointee(Receiver::StatusBar, raw), expected);
    }

    #[test]
    fn tree_views_take_their_own_numbers(message in 0x1100u32..0x1180, wparam in 0u64..8, lparam in 1u64..) {
        let raw = Raw { message, wparam, lparam };
        let expected = if message <= 0x1140 { Pointee::Same } else { pointee(Receiver::Other, raw) };
        prop_assert_eq!(pointee(Receiver::TreeView, raw), expected);
    }
}
