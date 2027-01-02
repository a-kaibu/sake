use proptest::prelude::*;
use sake_geom::{Point, Size};
use sake_ordered::BTreeMap;
use sake_winapi::error::WinError;
use sake_winapi::step::{Operation, Step};

use super::{Asked, CopyBitmap, CreateIconIndirect, Faces, Next, Plane, View, extent, hot_spot, listed_icon};
use crate::cursors::Picture;
use crate::cursors::Hcursor;
use crate::cursors::Cursors;
use crate::testing::guest_of;

proptest! {
    /// 色の面があれば同じ大きさのときだけ作れて、無ければ高さが半分。アイコンの熱点は中央、カーソルの熱点は渡した値のまま。
    #[test]
    fn the_extent_follows_the_faces(width in any::<u32>(), height in any::<u32>(), other in any::<u32>(), x in any::<u32>(), y in any::<u32>()) {
        let mask = Size { width, height };
        prop_assert_eq!(extent(mask, Some(mask)), Some(mask));
        let different = Size { width, height: height.wrapping_add((other % 7).saturating_add(1)) };
        prop_assert_eq!(extent(mask, Some(different)), None);
        let halved = extent(mask, None).ok_or_else(|| TestCaseError::fail("作れない"))?;
        prop_assert_eq!((halved.width, halved.height), (width, height / 2));
        let asked = Point { x, y };
        let cursor = hot_spot(false, asked, mask);
        prop_assert_eq!((cursor.x, cursor.y), (x.cast_signed(), y.cast_signed()));
        let icon = hot_spot(true, asked, mask);
        prop_assert_eq!((icon.x, icon.y), ((width / 2).cast_signed(), (height / 2).cast_signed()));
    }

    /// マスクの無いハンドルは NULL、大きさの違う色の面は ERROR_INVALID_PARAMETER、他は新しいハンドルを返す。
    #[test]
    fn the_copied_planes_decide_the_icon(icon in any::<bool>(), color_wide in 1_u32..4) {
        let mut cursors = Cursors::default();
        let mut memory = BTreeMap::new();
        let asked = Asked { icon, x: 1, y: 1, color: 7 };
        let mask = Plane { width: 2, height: 2, pixels: vec![0; 4] };
        let view = View { cursors: &mut cursors, guest: guest_of(&mut memory) };
        let none = CreateIconIndirect::resume(view, Next::Mask { asked }, None);
        let Ok(Step::Done(answer)) = none else { return Err(TestCaseError::fail("尋ねた")) };
        prop_assert_eq!((answer.value, answer.error), (0, None));
        let view = View { cursors: &mut cursors, guest: guest_of(&mut memory) };
        let second = CreateIconIndirect::resume(view, Next::Mask { asked }, Some(mask.clone()));
        let asks_color = matches!(second, Ok(Step::Ask(CopyBitmap { handle: 7, mono: false }, Next::Color { .. })));
        prop_assert!(asks_color);
        let color = Plane { width: color_wide, height: 2, pixels: vec![0; 8] };
        let view = View { cursors: &mut cursors, guest: guest_of(&mut memory) };
        let made = CreateIconIndirect::resume(view, Next::Color { asked, mask }, Some(color));
        let Ok(Step::Done(answer)) = made else { return Err(TestCaseError::fail("尋ねた")) };
        if color_wide == 2 {
            prop_assert!(answer.value != 0 && answer.error.is_none());
        } else {
            prop_assert_eq!((answer.value, answer.error), (0, Some(WinError::INVALID_PARAMETER)));
        }
    }

    /// 一覧の画像の面から作るアイコンは、色の面の大きさで、熱点は中央。
    #[test]
    fn an_icon_from_the_faces_is_centred(width in 1_u32..8, height in 1_u32..8) {
        let mut cursors = Cursors::default();
        let pixels = usize::try_from(width.wrapping_mul(height)).map_err(|_| TestCaseError::fail("大きさ"))?;
        let plane = |fill| Plane { width, height, pixels: vec![fill; pixels] };
        let handle = listed_icon(&mut cursors, Faces { mask: plane(0), color: plane(7) }).ok_or_else(|| TestCaseError::fail("作れない"))?;
        let picture = cursors.picture(Hcursor(handle)).ok_or_else(|| TestCaseError::fail("無い"))?;
        let Picture::Indirect(made) = picture else { return Err(TestCaseError::fail("形")) };
        prop_assert_eq!(made.size, Size { width, height });
        prop_assert_eq!(made.hot, Point { x: (width / 2).cast_signed(), y: (height / 2).cast_signed() });
    }
}
