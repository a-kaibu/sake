//! DC の無い表での答えと、灰色に描く大きさ。

use proptest::prelude::*;
use sake_kernel32_core::codepage::CodePage;
use sake_winapi::args::{DataLength, Hdc, Number};
use sake_winapi::guest::{Guest, Va};

use super::{Lettered, get_glyph_outline_a, get_glyph_outline_w, grayed, smoothing};
use crate::glyphform::{LineBox, Shade, is_gray_measured};
use crate::lettering::tests::Bare;
use crate::scaling::Rows;
use crate::testing::Placed;
use crate::typeface::system::tests::msgothic;
use crate::typeface::system::{self, Asked};
use crate::typeface::tests::logical;

/// MAT2 を置く番地。
const MATRIX: u32 = 0x2000;

proptest! {
    /// NULL の DC は、単位行列なら何も書かずに GDI_ERROR、そうでなければ断る。
    #[test]
    fn a_null_dc_answers_only_an_identity_matrix(diagonal in prop_oneof![Just(0x0001_0000u32), any::<u32>()], letter in 0x20u32..0x7F) {
        let bytes = [diagonal, 0, 0, 0x0001_0000].map(u32::to_le_bytes).concat();
        let (mut fonts, mut memory) = (Bare(1), Placed((MATRIX..).zip(bytes).collect()));
        for call in [get_glyph_outline_a, get_glyph_outline_w] {
            let lent = Lettered { fonts: &mut fonts, guest: Guest::sole(&mut memory), code_page: CodePage::Western };
            let answer = call(lent, (Hdc(0), Number(letter), Number(1), Va::new(0), DataLength(0), Va::new(0), Va::new(MATRIX)));
            prop_assert_eq!(answer.map(|answer| answer.value).ok(), (diagonal == 0x0001_0000).then_some(u32::MAX));
        }
        prop_assert_eq!(memory.0.len(), 16);
    }
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(16))]

    /// 灰色の形は、確かめた大きさの面にだけ描ける。
    #[test]
    fn a_face_is_grayed_only_at_measured_sizes(height in -40i32..-7) {
        let files = msgothic();
        let font = logical(height);
        let face = system::find(&files, b"MS Gothic", Asked { charset: 0, pitch_and_family: 0, weight: 0, italic: false }, CodePage::Japanese).unwrap();
        let metrics = system::metrics(&files, face, &font).unwrap();
        let found = system::sized(&files, face, &font).unwrap();
        let glyph = found.placed(u32::from(b'A')).unwrap().0;
        let lines = LineBox::from(Rows { ascent: metrics.ascent, descent: metrics.descent });
        let drawn = grayed(&found, glyph, Shade::Of16, lines);
        prop_assert_eq!(drawn.is_ok(), is_gray_measured(found.size, found.bold, smoothing(&found)));
    }
}
