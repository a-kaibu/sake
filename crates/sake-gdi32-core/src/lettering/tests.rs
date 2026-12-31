//! DC の無い表で、どの関数も DC でないハンドルの答えになる。

use proptest::prelude::*;
use sake_font::strike::StrikeError;
use sake_font::sysface::FontFile;
use sake_kernel32_core::codepage::CodePage;
use sake_winapi::guest::Guest;
use sake_winapi::step::{Answer, Halt};

use super::{Lettered, Lettering, is_no_dc, is_stock, source, system_halt};
use crate::dc::Hgdi;
use crate::logfont::Font;
use crate::memfonts::Registered;
use crate::state::{Bitmap, DcState, Trace};
use crate::stockraster::Raster;
use crate::testing::Placed;
use crate::typeface::system::SystemError;

/// 生きたオブジェクトの番号だけを持つ、DC の無い表。
pub(crate) struct Bare(pub u32);

impl Lettering for Bare {
    fn state(&self, _: Hgdi) -> Option<&DcState> {
        None
    }

    fn is_live(&self, handle: Hgdi) -> bool {
        handle.0 == self.0
    }

    fn font(&self, _: Hgdi) -> Option<&Font> {
        None
    }

    fn system_font(&self) -> Option<Hgdi> {
        None
    }

    fn registered(&self, _: u32) -> Option<&Registered> {
        None
    }

    fn files(&self) -> &[FontFile] {
        &[]
    }

    fn raster(&self, _: Hgdi) -> Option<&Raster> {
        None
    }

    fn bitmap(&self, _: Hgdi) -> Option<&Bitmap> {
        None
    }

    fn text_used(&mut self, _: Hgdi, _: Trace) {}

    fn measured(&mut self, _: bool) -> bool {
        false
    }

    fn used(&mut self, _: Hgdi) {}
}

/// DC の無い表を借りた処理の答えの値。
pub(crate) fn asked(live: u32, call: impl FnOnce(Lettered<'_>) -> Result<Answer, Halt>) -> Option<u32> {
    let (mut fonts, mut memory) = (Bare(live), Placed::default());
    call(Lettered { fonts: &mut fonts, guest: Guest::sole(&mut memory), code_page: CodePage::Western }).ok().map(|answer| answer.value)
}

proptest! {
    /// NULL と DC でない生きたオブジェクトは DC でなく、表は引けず、SYSTEM_FONT も選んでいない。
    #[test]
    fn a_null_handle_is_not_a_dc(live: u32, dc: u32) {
        let fonts = Bare(live);
        prop_assert_eq!(is_no_dc(&fonts, dc), dc == 0 || dc == live);
        prop_assert!(source(&fonts, dc).is_err());
        prop_assert_eq!(is_stock(&fonts, dc).ok(), Some(false));
    }

    /// 寸法を引けない理由は、面の無いことだけが内部の障害。
    #[test]
    fn the_system_errors_keep_their_reasons(at in 0usize..6) {
        let errors = [SystemError::NoFace, SystemError::Unsized, SystemError::MissingGlyph, SystemError::Undrawable, SystemError::Strike(StrikeError::NoGlyph), SystemError::Linked];
        let halt = system_halt(errors[at]);
        prop_assert_eq!(matches!(halt, Halt::Broken(_)), at == 0);
    }
}
