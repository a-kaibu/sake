//! 画素のビットの並びと、升に分けた平均の色の性質。

#[cfg(test)]
mod values {
    use proptest::prelude::*;
    use sake_raster::geom::{Rect, Size, Span};
    use sake_raster::grid::{Grid, Part, Same};
    use sake_raster::pixels::{Channels, Masks, Widen, read_le, write_le};

    /// 幅 `wide` の連続したビットを、下から `at` の位置に置いたマスク (32 ビットから溢れる分は落ちる)。
    fn field((at, wide): (u32, u32)) -> u32 {
        u32::MAX.checked_shr(32u32.wrapping_sub(wide)).unwrap_or(0) << at
    }

    /// 隙間を空けて並ぶ三つの欄 (位置と幅)。幅は `least` から 8、順は赤・緑・青のどれが下でもよい。
    fn fields(least: u32) -> impl Strategy<Value = [(u32, u32); 3]> {
        (prop::array::uniform3((0..3u32, least..9)), 0..6usize).prop_map(|(parts, order)| {
            let mut at = 0u32;
            let laid = parts.map(|(gap, wide)| {
                let start = at.wrapping_add(gap);
                at = start.wrapping_add(wide);
                (start, wide)
            });
            [[0, 1, 2], [0, 2, 1], [1, 0, 2], [1, 2, 0], [2, 0, 1], [2, 1, 0]][order].map(|index: usize| laid[index])
        })
    }

    /// 升の色の、二桁の 16 進の並び。
    fn written(colors: &[u8]) -> String {
        let digit = |value: u8| char::from(b"0123456789abcdef"[usize::from(value)]);
        colors.iter().flat_map(|value| [digit(value >> 4), digit(value & 15)]).collect()
    }

    fn grid(colors: &[u8]) -> Grid {
        Grid::read(&written(colors)).unwrap()
    }

    /// 少ない種類の値だけの、升の色の全て。
    fn colors() -> impl Strategy<Value = Vec<u8>> {
        (any::<u8>(), 0..6u8, prop::collection::vec(any::<u8>(), 2304)).prop_map(|(base, spread, noise)| noise.into_iter().map(|value| base.saturating_add(value.checked_rem(spread).unwrap_or(0))).collect())
    }

    proptest! {
        /// マスクは、三つの欄がどれも 5 ビット以上で重ならないときだけ作れる。欄の最大の値は幅の分の 1 の並び。
        #[test]
        fn masks_take_wide_separate_fields(fields in fields(1), same in prop::option::of(0..3usize)) {
            let mut words = fields.map(field);
            if let Some(at) = same {
                words[at] = words[[1, 2, 0][at]];
            }
            let masks = Masks::from_words(words);
            prop_assert_eq!(masks.is_some(), same.is_none() && fields.iter().all(|(_, wide)| *wide >= 5));
            if let Some(masks) = masks {
                prop_assert_eq!(masks.limits(), fields.map(|(_, wide)| field((0, wide))));
            }
            // 途中の抜けた並びは欄でない。
            let (at, wide) = fields[2];
            prop_assert_eq!(Masks::from_words([words[0], words[1], field((at, wide)) & !(2 << at)]).is_some(), masks.is_some() && wide < 2);
        }

        /// 詰めた画素の欄は、8 ビットの色の上のビット。広げて戻すと同じ画素になり、欄の外のビットは 0。
        #[test]
        fn packed_channels_keep_their_top_bits(fields in fields(5), color in any::<[u8; 3]>()) {
            let masks = Masks::from_words(fields.map(field)).unwrap();
            let of = |[red, green, blue]: [u8; 3]| Channels { red: red.into(), green: green.into(), blue: blue.into() };
            let raw = masks.pack(of(color));
            prop_assert_eq!(raw & !fields.map(field).into_iter().fold(0, |all, one| all | one), 0);
            for ((at, wide), value) in fields.into_iter().zip(color) {
                prop_assert_eq!(raw >> at & field((0, wide)), u32::from(value) >> 8u32.wrapping_sub(wide));
            }
            for widen in [Widen::Repeat, Widen::Zero] {
                prop_assert_eq!(masks.pack(of(masks.unpack(raw, widen))), raw);
            }
        }

        /// 1 から 4 バイトの値を書いて読むと下のバイトが戻り、他のバイトは変わらない。長さが違うか端を越えれば何も変えない。
        #[test]
        fn words_are_read_as_they_were_written(bytes in prop::collection::vec(any::<u8>(), 0..12), start in 0..14usize, len in 0..6usize, raw: u32) {
            let span = Span { start, len };
            let mut after = bytes.clone();
            let fits = (1..=4).contains(&len) && start.wrapping_add(len) <= bytes.len();
            prop_assert_eq!(write_le(&mut after, span, raw).is_some(), fits);
            prop_assert_eq!(read_le(&bytes, span).is_some(), fits);
            if !fits {
                prop_assert_eq!(after, bytes);
                return Ok(());
            }
            let kept = u32::MAX >> 32u32.wrapping_sub(u32::try_from(len).unwrap() << 3);
            prop_assert_eq!(read_le(&after, span), Some(raw & kept));
            for (at, (new, old)) in after.iter().zip(&bytes).enumerate() {
                prop_assert_eq!(*new, if (start..start.wrapping_add(len)).contains(&at) { raw.to_le_bytes()[at.wrapping_sub(start)] } else { *old });
            }
        }

        /// 違いは、見えている升の色の差の合計と、差が許す幅より大きい色を持つ升の数。同じと答えるのは、見えている升の割合に
        /// 合わせた上限に両方が収まるとき。
        #[test]
        fn differences_count_the_shown_cells(one in colors(), other in colors(), gap in 0..8u8, visible in prop::array::uniform4(0..33i64), limit in (0..900u32, 0..20_000u32)) {
            let (a, b) = (grid(&one), grid(&other));
            prop_assert_eq!(a.hex(), written(&one));
            let [left, top, right, bottom] = visible;
            let part = Part::inside(Size { width: 32, height: 24 }, Rect { left, top, right, bottom });
            let mut expected = [0u32; 3];
            for (at, (x, y)) in one.chunks(3).zip(other.chunks(3)).enumerate() {
                let (row, column) = (i64::try_from(at >> 5).unwrap(), i64::try_from(at & 31).unwrap());
                if !(left..right).contains(&column) || !(top..bottom).contains(&row) {
                    continue;
                }
                let gaps: Vec<u8> = x.iter().zip(y).map(|(x, y)| x.abs_diff(*y)).collect();
                let more = [1, u32::from(gaps.iter().any(|found| *found > gap)), gaps.iter().copied().map(u32::from).sum()];
                expected = [0, 1, 2].map(|index: usize| expected[index].wrapping_add(more[index]));
            }
            let [shown, cells, total] = expected;
            let found = a.difference(&b, &part, gap);
            prop_assert_eq!((found.cells, found.total), (cells, total));
            prop_assert_eq!(a.difference(&a, &part, gap).total, 0);
            let same = Same { gap, cells: limit.0, total: limit.1 };
            let within = |found: u32, limit: u32| u64::from(found).wrapping_mul(768) <= u64::from(limit).wrapping_mul(u64::from(shown));
            prop_assert_eq!(a.is(&b, &part, same), shown > 0 && within(cells, same.cells) && within(total, same.total));
        }

        /// 一色なのは、どの升も始めの升との差が許す幅の内のとき。
        #[test]
        fn a_blank_screen_has_one_color(colors in colors(), slack in 0..6u8) {
            let blank = colors.iter().enumerate().all(|(at, value)| value.abs_diff(colors[at.checked_rem(3).unwrap()]) <= slack);
            prop_assert_eq!(grid(&colors).is_blank(slack), blank);
        }
    }
}
