//! 描画のバッファの規則の性質。写す四角は、点を一つずつ数える素直な数え方と比べる。

use super::{Change, Form, Params, dib_size, form, handle, left, entered, params, pieces, turned};
use sake_winapi::word::Word;
use proptest::prelude::{ProptestConfig, Strategy, any, prop, prop_assert, prop_assert_eq, prop_oneof, proptest};
use sake_raster::geom::{Point, Rect, Size};

/// 小さい格子の四角。
fn small() -> impl Strategy<Value = Rect<i32>> {
    (-3i32..8, -3i32..8, -3i32..8, -3i32..8).prop_map(|(left, top, right, bottom)| Rect { left, top, right, bottom })
}

/// 境の値と、どの値も。
fn side() -> impl Strategy<Value = i32> {
    prop_oneof![-70i32..70, prop::sample::select(vec![i32::MIN, i32::MIN + 1, i32::MAX - 31, i32::MAX - 30, i32::MAX]), any::<i32>()]
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(500))]

    #[test]
    fn params_are_read_at_both_widths(size in any::<u32>(), exclude in any::<u32>(), blend in any::<u32>()) {
        let mut narrow = [0u8; 24];
        for (to, from) in narrow.iter_mut().zip([size, 0, exclude, blend].iter().flat_map(|word| word.to_le_bytes())) {
            *to = from;
        }
        prop_assert_eq!(params(Word::Narrow, narrow), Some(Params { sized: size == 16, exclude, blend }));
        let mut wide = [0u8; 24];
        for (to, from) in wide.iter_mut().zip([size, 0, exclude, 0, blend, 0].iter().flat_map(|word| word.to_le_bytes())) {
            *to = from;
        }
        prop_assert_eq!(params(Word::Wide, wide), Some(Params { sized: size == 24, exclude, blend }));
    }

    #[test]
    fn the_pieces_cover_the_rest_once(area in small(), exclude in prop::option::of(small())) {
        if !area.is_empty() {
            let parts = pieces(area, exclude);
            for x in -4..9 {
                for y in -4..9 {
                    let wanted = usize::from(area.contains(Point { x, y }) && !exclude.is_some_and(|exclude| exclude.contains(Point { x, y })));
                    prop_assert_eq!(parts.iter().filter(|piece| piece.contains(Point { x, y })).count(), wanted);
                }
            }
        }
    }

    #[test]
    fn the_dib_holds_the_rect(format in 0u32..6, left_side in side(), top in side(), right in side(), bottom in side()) {
        let area = Rect { left: left_side, top, right, bottom };
        let (wide, high) = (i64::from(right).saturating_sub(left_side.into()), i64::from(bottom).saturating_sub(top.into()));
        prop_assert_eq!(turned(area), left_side > right || top > bottom);
        let Some(form) = form(format) else {
            prop_assert!(format > 3);
            return Ok(());
        };
        // 白黒の幅は 32 の倍数へ切り上げる。
        let across = if format == 3 { wide.saturating_add(31).div_euclid(32).saturating_mul(32) } else { wide };
        let fits = wide > 0 && high > 0 && high <= i64::from(i32::MAX) && across <= i64::from(i32::MAX) && (format != 3 || wide.saturating_add(31) <= i64::from(i32::MAX));
        let expected = fits.then(|| Size { width: i32::try_from(across).unwrap_or(0), height: i32::try_from(if format >= 2 { high.saturating_neg() } else { high }).unwrap_or(0) });
        prop_assert_eq!(dib_size(form, area), expected);
        prop_assert_eq!(form.mono(), format == 3);
        prop_assert_eq!(form.lends_bits(), format != 0);
    }

    #[test]
    fn a_change_keeps_the_colour(raw: u32, alpha: u8, format in 0u32..4) {
        prop_assert_eq!(Change::Erase.raw(raw), 0);
        prop_assert_eq!(Change::Alpha(alpha).raw(raw), raw & 0x00FF_FFFF | u32::from(alpha) << 24);
        if let Some(form) = form(format) {
            prop_assert!(Change::Erase.fits(form));
            prop_assert_eq!(Change::Alpha(alpha).fits(form), matches!(form, Form::Dib | Form::TopDown));
        }
    }

    #[test]
    fn handles_differ_and_counts_return(begun in 0u32..100_000, inits in any::<u32>()) {
        prop_assert!(handle(begun).zip(handle(begun.saturating_add(1))).is_some_and(|(first, next)| first != 0 && next > first));
        prop_assert_eq!(left(entered(inits)), Some(inits.min(u32::MAX.saturating_sub(1))));
        prop_assert_eq!(left(0), None);
    }
}

#[test]
fn a_monochrome_width_rounds_up_to_32() {
    for (width, across) in [(1, 32), (32, 32), (33, 64)] {
        let area = Rect { left: 0, top: 0, right: width, bottom: 1 };
        assert_eq!(dib_size(Form::TopDownMono, area), Some(Size { width: across, height: -1 }), "{width}");
    }
}
