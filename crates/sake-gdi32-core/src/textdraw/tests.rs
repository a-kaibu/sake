//! DC でないハンドルの文字の描画。

use proptest::prelude::*;
use sake_font::sysface::FontFile;
use sake_geom::Point;
use sake_kernel32_core::codepage::CodePage;
use sake_winapi::args::{Coord, DataLength, Flags, Hdc};
use sake_winapi::guest::{Guest, Va};

use super::{Frame, Writing, ext_text_out_a, ext_text_out_w, glyph_run, label, label_size, text_out_a, text_out_w};
use crate::canvas::fake::Fake;
use crate::clipping::Table as _;
use crate::dc::Hgdi;
use crate::drawing::testing::{DC, canvas};
use crate::lettering::Lettering;
use crate::logfont::Font;
use crate::memfonts::Registered;
use crate::state::{Bitmap, DcState, Trace};
use crate::stockraster::Raster;
use crate::testing::Placed;
use crate::look::Smoothing;
use crate::surface::Rgb;

impl Lettering for Fake {
    fn state(&self, dc: Hgdi) -> Option<&DcState> {
        self.dc(dc)
    }

    fn is_live(&self, handle: Hgdi) -> bool {
        self.dc(handle).is_some()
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

    fn bitmap(&self, handle: Hgdi) -> Option<&Bitmap> {
        crate::canvas::Canvas::bitmap(self, handle)
    }

    fn text_used(&mut self, _: Hgdi, _: Trace) {}

    fn measured(&mut self, _: bool) -> bool {
        false
    }

    fn used(&mut self, _: Hgdi) {}
}

proptest! {
    /// DC でないハンドルには描かない: A の関数の NULL の DC は FALSE、W の関数の DC でないハンドルは FALSE。
    /// フォントの無い DC の文字は断る。
    #[test]
    fn a_null_handle_draws_nothing(x in -64i32..64, y in -64i32..64, len in 1u32..4) {
        let mut table = canvas();
        let mut memory = Placed((0x1000..0x1010).map(|at| (at, b'A')).collect());
        let at = (Coord(x), Coord(y));
        macro_rules! writing {
            () => {
                Writing { table: &mut table, guest: Guest::sole(&mut memory), code_page: CodePage::Western }
            };
        }
        let plain = (Hdc(0), at.0, at.1, Va::new(0x1000), DataLength(len));
        prop_assert_eq!(text_out_a(writing!(), plain).map(|answer| answer.value).ok(), Some(0));
        prop_assert_eq!(text_out_w(writing!(), plain).map(|answer| answer.value).ok(), Some(0));
        let chosen = (Hdc(0), at.0, at.1, Flags(0), Va::new(0), Va::new(0x1000), DataLength(len), Va::new(0));
        prop_assert_eq!(ext_text_out_a(writing!(), chosen).map(|answer| answer.value).ok(), Some(0));
        prop_assert_eq!(ext_text_out_w(writing!(), chosen).map(|answer| answer.value).ok(), Some(0));
        prop_assert!(glyph_run(writing!(), Hdc(0), at, (vec![0], vec![1]), Frame::default()).is_err());
        prop_assert!(label_size(&table, DC, b"A").is_err());
        let target = crate::drawing::draw_target(&table, Hdc(DC)).unwrap();
        let origin = Point { x: i64::from(x), y: i64::from(y) };
        let black = (Rgb { red: 0, green: 0, blue: 0 }, Smoothing::Font);
        let labelled = label(writing!(), DC, &target, origin, b"A", black);
        prop_assert!(labelled.is_err());
    }
}
