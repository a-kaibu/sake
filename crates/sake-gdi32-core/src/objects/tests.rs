//! 種類ごとの答えの性質。

use proptest::prelude::*;
use sake_winapi::error::WinError;
use sake_winapi::step::{Answer, Halt};

use super::*;

/// ハンドル 1 だけがある表。
struct One(Option<Kind>, Option<Gone>);

impl Table for One {
    fn display(&self, _: Hgdi) -> bool {
        false
    }

    fn kind(&self, handle: Hgdi) -> Option<Kind> {
        self.0.filter(|_| handle.0 == 1)
    }

    fn gone(&self, _: Hgdi) -> Option<Gone> {
        self.1
    }
}

fn kind() -> impl Strategy<Value = Kind> {
    let life = prop_oneof![Just(Life::Live), Just(Life::Deleted)];
    let format = prop_oneof![Just(Format::Windows), Just(Format::Enhanced)];
    prop_oneof![
        Just(Kind::MemoryDc),
        Just(Kind::ShownDc),
        Just(Kind::Bitmap),
        Just(Kind::Brush),
        Just(Kind::Palette),
        Just(Kind::Pen),
        life.clone().prop_map(Kind::Font),
        life.prop_map(Kind::ColorSpace),
        Just(Kind::Region),
        format.clone().prop_map(Kind::MetaDc),
        format.prop_map(Kind::Metafile),
    ]
}

proptest! {
    /// GetObjectType は種類の番号を答え、UnrealizeObject はブラシとペンだけを受ける。
    #[test]
    fn answers_follow_the_kind(kind in kind()) {
        let mut table = One(Some(kind), None);
        let typed = kind.object_type().map(Answer::new).ok_or(Halt::Refused(Gdi32Case::ScreenAndWindowDc.into()));
        prop_assert_eq!(get_object_type(&mut table, (Hgdi(1),)), typed);
        let unrealized = match kind {
            Kind::Brush => Ok(Answer::new(TRUE)),
            Kind::Pen => Ok(Answer::new(FALSE)),
            Kind::MemoryDc | Kind::ShownDc | Kind::Bitmap | Kind::Palette | Kind::Font(_) | Kind::ColorSpace(_) | Kind::Region | Kind::MetaDc(_) | Kind::Metafile(_) => Err(Halt::Refused(Gdi32Case::NotBrushOrPen.into())),
        };
        prop_assert_eq!(unrealize_object(&mut table, (Hgdi(1),)), unrealized);
    }

    /// NULL と消えたハンドルの答え。
    #[test]
    fn missing_handles(handle in 2_u32..) {
        let invalid = Ok(Answer::fail(WinError::INVALID_HANDLE, 0));
        prop_assert_eq!(get_object_type(&mut One(None, None), (Hgdi(0),)), invalid);
        prop_assert_eq!(get_object_type(&mut One(None, Some(Gone::Metafile)), (Hgdi(handle),)), invalid);
        prop_assert_eq!(get_object_type(&mut One(None, Some(Gone::Pen)), (Hgdi(handle),)), Ok(Answer::new(1)));
        prop_assert_eq!(unrealize_object(&mut One(None, None), (Hgdi(0),)), Ok(Answer::new(FALSE)));
    }

    /// 標準のオブジェクトは消えず、選んでいないペン・ブラシ・ビットマップ・領域は表から消える。
    #[test]
    fn deletion_follows_use(kind in kind(), stock in any::<bool>(), in_use in any::<bool>()) {
        let found = deletion(Some(kind), Standing { stock, in_use });
        if stock {
            prop_assert_eq!(found, Deletion::Untouched);
        } else if matches!(kind, Kind::Pen | Kind::Brush | Kind::Bitmap) {
            prop_assert_eq!(found, if in_use { Deletion::Doom } else { Deletion::Remove });
        }
        prop_assert_eq!(deletion(None, Standing { stock: false, in_use }), Deletion::Missing);
    }
}
