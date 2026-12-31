use proptest::prelude::*;
use sake_font::ttf;
use sake_geom::{Point, Size};
use sake_kernel32_core::codepage::CodePage;
use sake_raster::gdi::boxglyph::{Asked, Face, Scale};

use super::sansserif::is_named;
use super::system::{draws_own_glyph, draws_strike};
use super::system::tests::msgothic;
use super::encoding::{is_trail, units};
use super::metrics::{charcode_width, measure_memfont, measure_system};
use super::truetype::{abc, glyph_image, sized};
use super::wire::{GlyphMetrics, glyphmetrics_bytes, size_bytes, textmetricw_bytes};
use crate::logfont::Font;
use crate::memfonts::tests::smallest_font;
use crate::smooth::Smooth;

/// 高さ `height` の論理フォント。
pub(crate) fn logical(height: i32) -> Font {
    let mut logfont = [0u8; 60];
    for (slot, byte) in logfont.iter_mut().zip(height.to_le_bytes()) {
        *slot = byte;
    }
    Font::from_logfont(&logfont)
}

proptest! {
    #[test]
    fn a_trail_byte_is_in_one_of_two_ranges(byte: u8) {
        prop_assert_eq!(is_trail(byte), (0x40..=0xFC).contains(&byte) && byte != 0x7F);
    }

    /// 累積の幅はバイトの数だけあって、最後は全体の幅。
    #[test]
    fn the_cumulative_widths_end_at_the_total(bytes in proptest::collection::vec(0x20u8..0x7F, 1..20)) {
        let measure = measure_system(&bytes, true);
        prop_assert!(measure.is_some());
        let measure = measure.into_iter().next();
        let ends = measure.map(|measure| (measure.cumulative_by_byte.len(), measure.cumulative_by_byte.last().copied() == Some(i64::from(measure.width))));
        prop_assert_eq!(ends, Some((bytes.len(), true)));
        let mut read = units(&bytes);
        let count = std::iter::from_fn(|| read.read()).count();
        prop_assert_eq!(count, bytes.len());
    }

    /// 1 バイトの番号の幅はそのバイトの文字列の幅と同じ。
    #[test]
    fn a_single_byte_code_is_as_wide_as_its_text(byte in 0x20u8..0x7F) {
        let text = measure_system(&[byte], false).map(|measure| measure.width);
        prop_assert_eq!(charcode_width(u32::from(byte)), text);
    }

    /// グリフの無いフォントは、大きさも幅も像も決まらない。
    #[test]
    fn a_font_without_outlines_is_not_measured(height in -200i32..200, byte in 0x20u8..0x7F) {
        let font = ttf::parse(&smallest_font(false));
        prop_assert!(font.is_some());
        let logical = logical(height);
        let scale = Scale::new(Face { upm: 1000, head_box: (0, -200, 1000, 800), line: (800, -200, 0), windows: None }, Asked { height: -16, bold: false, italic: false });
        prop_assert!(scale.is_some());
        if let Some(font) = &font {
            prop_assert!(sized(font, &logical).is_none());
            prop_assert!(abc(font, &logical, u16::from(byte), Smooth::Bilevel).is_none());
            prop_assert!(measure_memfont(font, &logical, &[byte], 0, false).is_err());
            if let Some(scale) = &scale {
                prop_assert!(glyph_image(font, scale, u16::from(byte)).is_none());
            }
        }
    }

    #[test]
    fn the_abi_bytes_keep_their_fields(longs: [i32; 11], chars: [u16; 4], tail: [u8; 5], [width, height]: [i32; 2], advance in -100i64..100) {
        let text = textmetricw_bytes(longs, chars, tail);
        prop_assert_eq!(text.len(), 60);
        prop_assert!(text.ends_with(&[0, 0, 0]));
        let size = size_bytes(Size { width, height });
        prop_assert_eq!(size, [width.to_le_bytes(), height.to_le_bytes()].concat());
        let metrics = GlyphMetrics { black: Size { width: 3, height: 4 }, origin: Point { x: i64::from(width), y: i64::from(height) }, advance };
        let glyph = glyphmetrics_bytes(metrics);
        prop_assert_eq!(glyph.map(|bytes| bytes.len()), Some(20));
        let wide = GlyphMetrics { advance: 40_000, ..metrics };
        prop_assert!(glyphmetrics_bytes(wide).is_none());
    }
}

proptest! {
    /// "MS Sans Serif" は、日本語版で NUL までの名前が ASCII の大文字と小文字を除いて同じときだけ。
    #[test]
    fn the_sans_serif_name_ends_at_the_first_nul(upper: bool, tail: Vec<u8>) {
        let name = if upper { b"MS SANS SERIF\0".to_vec() } else { b"ms sans serif\0".to_vec() };
        let name: Vec<u8> = name.into_iter().chain(tail).collect();
        prop_assert!(is_named(&name, CodePage::Japanese));
        prop_assert!(!is_named(&name, CodePage::Western));
    }

    /// なめらかにする品質 (4) だけが gasp に従い、7 からの品質は描かない。
    #[test]
    fn only_measured_qualities_are_drawn(quality: u8, gray: Option<bool>) {
        prop_assert_eq!(draws_strike(quality, gray), quality < 7 && (quality != 4 || gray == Some(false)));
    }
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(24))]

    /// つないだ中点の他の字は、面の自分のグリフで描く。
    #[test]
    fn every_letter_but_the_middle_dot_is_its_own(code in 0u32..0x3_0000, japanese: bool) {
        let files = msgothic();
        let page = if japanese { CodePage::Japanese } else { CodePage::Western };
        prop_assume!(code != 0xFF65);
        prop_assert!(draws_own_glyph(&files[0].faces[2], code, page));
    }
}
