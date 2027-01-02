//! アイコンのハンドルの種類と CreateIcon・DestroyIcon・CopyIcon の性質。

use sake_geom::Size;
use proptest::prelude::*;
use sake_ordered::BTreeMap;
use sake_winapi::args::{Extent, Hicon, Hinstance, Number};
use sake_winapi::error::WinError;
use sake_winapi::guest::Va;
use sake_winapi::step::{Answer, Halt};

use super::{Copied, Iconing, SharedHandles, Sized, Standing, copied, copy_icon, create_icon, destroy_icon, sized, standing};
use crate::captionicons::CaptionIcons;
use crate::classes::Class;
use crate::cursors::calls::{Creating, SharedCursors};
use crate::cursors::{Cursors, Hcursor, Picture};
use crate::testing::{guest_of, memory_at};

const PLANES: u32 = 0x3_0000;
const SHARED: SharedHandles = SharedHandles { icons: SharedCursors { first: 0x0001_0005, count: 2 }, cursors: SharedCursors { first: 0x0001_0009, count: 2 } };

/// 8×1 の白黒のアイコンを作る。
fn make(cursors: &mut Cursors, and: u8) -> Option<u32> {
    let mut memory = memory_at(PLANES, &[u32::from_le_bytes([and, 0, 0, 0])]);
    let view = Creating { cursors, guest: guest_of(&mut memory) };
    let args = (Hinstance(0), Extent(8), Extent(1), Number(1), Number(1), Va::new(PLANES), Va::new(PLANES.wrapping_add(2)));
    create_icon(view, args).ok().map(|answer| answer.value)
}

/// クラスもウィンドウのアイコンも無い借りる状態。
fn iconing<'a>(cursors: &'a mut Cursors, classes: &'a BTreeMap<u16, Class>, made: &'a CaptionIcons) -> Iconing<'a> {
    Iconing { cursors, classes, made, shared: SHARED }
}

/// 答えの値と最後のエラー。
fn answered(answer: Result<Answer, Halt>) -> Option<(u32, Option<WinError>)> {
    answer.ok().map(|answer| (answer.value, answer.error))
}

proptest! {
    /// 作ったアイコンは壊すまで面を持ち、二度目の DestroyIcon はハンドルでない値の失敗。
    #[test]
    fn a_created_icon_keeps_its_planes_until_destroyed(and in any::<u8>()) {
        let (mut cursors, classes, made) = (Cursors::default(), BTreeMap::default(), CaptionIcons::default());
        let Some(icon) = make(&mut cursors, and) else { return Err(TestCaseError::fail("作らない")) };
        let drawn = cursors.picture(Hcursor(icon)).cloned();
        let kept = matches!(&drawn, Some(Picture::Mono(mono)) if mono.size == Size { width: 8, height: 1 } && mono.planes[0].first() == Some(&and));
        prop_assert!(kept);
        prop_assert_eq!(answered(destroy_icon(iconing(&mut cursors, &classes, &made), (Hicon(icon),))), Some((1, None)));
        prop_assert_eq!(answered(destroy_icon(iconing(&mut cursors, &classes, &made), (Hicon(icon),))), Some((0, Some(WinError::INVALID_CURSOR_HANDLE))));
    }

    /// 写しは元と違う新しいハンドルで、同じ絵。
    #[test]
    fn a_copy_is_a_new_handle_of_the_same_picture(and in any::<u8>()) {
        let (mut cursors, classes, made) = (Cursors::default(), BTreeMap::default(), CaptionIcons::default());
        let Some(icon) = make(&mut cursors, and) else { return Err(TestCaseError::fail("作らない")) };
        let Some((copy, None)) = answered(copy_icon(iconing(&mut cursors, &classes, &made), (Hicon(icon),))) else { return Err(TestCaseError::fail("写さない")) };
        prop_assert_ne!(copy, icon);
        prop_assert_eq!(cursors.picture(Hcursor(copy)), cursors.picture(Hcursor(icon)));
        let stock = SHARED.icons.first;
        let Some((copy, None)) = answered(copy_icon(iconing(&mut cursors, &classes, &made), (Hicon(stock),))) else { return Err(TestCaseError::fail("写さない")) };
        prop_assert_eq!(cursors.picture(Hcursor(copy)), Some(&Picture::Stock(Hcursor(stock))));
        prop_assert_eq!(answered(copy_icon(iconing(&mut cursors, &classes, &made), (Hicon(0),))), Some((0, Some(WinError::INVALID_CURSOR_HANDLE))));
    }

    /// ハンドルの種類は、振った関数で決まる。
    #[test]
    fn a_handle_is_known_by_the_function_that_made_it(and in any::<u8>(), ahead in 0_u32..2) {
        let (mut cursors, made) = (Cursors::default(), CaptionIcons::default());
        let Some(icon) = make(&mut cursors, and) else { return Err(TestCaseError::fail("作らない")) };
        let kind = |cursors: &Cursors, handle| standing(cursors, &made, SHARED, Hcursor(handle));
        prop_assert_eq!(kind(&cursors, icon), Standing::Created);
        prop_assert_eq!(kind(&cursors, SHARED.icons.first.wrapping_add(ahead.wrapping_mul(2))), Standing::Stock);
        prop_assert_eq!(kind(&cursors, SHARED.cursors.first.wrapping_add(ahead.wrapping_mul(2))), Standing::Cursor);
        prop_assert_eq!(kind(&cursors, 0), Standing::Nothing);
        prop_assert_eq!(copied(Standing::Stock, None).ok(), Some(Copied::Made(Some(WinError::INVALID_HANDLE))));
        prop_assert_eq!(copied(Standing::Nothing, None).ok(), Some(Copied::Nothing));
        prop_assert!(copied(Standing::Held, None).is_err());
    }

    /// 共有のカーソルは共有のアイコンの後に並ぶ。
    #[test]
    fn the_shared_icons_come_before_the_cursors(icons in 0_u32..8, cursors in 0_u32..8) {
        let handles = (0..icons).map(|_| false).chain((0..cursors).map(|_| true));
        let first = SHARED.icons.first;
        let want = SharedHandles { icons: SharedCursors { first, count: icons }, cursors: SharedCursors { first: first.wrapping_add(icons.wrapping_mul(2)), count: cursors } };
        prop_assert_eq!(SharedHandles::after(Hcursor(first), handles), want);
    }

    /// CreateIcon の大きさ: 負の高さは拒み、正の大きさはそのまま作る。
    #[test]
    fn a_size_is_made_only_when_both_sides_are_positive(width in -4_i32..4, height in -4_i32..4) {
        let got = sized(Size { width, height });
        prop_assert_eq!(got.is_none(), height < 0);
        if width > 0 && height > 0 {
            prop_assert_eq!(got, Some(Sized::Make(width.cast_unsigned(), height.cast_unsigned())));
        }
    }
}
