//! GDI と DIB (guest/gdi.c と sake::win::gdi::surface)。
//!
//! - 縦断シナリオ: 偽のホストで、ゲストの出力が Windows 実機 (`guest/gdi.golden`) と同じ。
//! - 画素の規則の性質試験: 行の帯の位置は単純な模型 (向き・行の幅) と同じ、色の変換は表せる
//!   色で往復する、最も近い色は全ての色より遠くない、三項の ROP は名前のある ROP の式と同じ。

#[cfg(test)]
mod gdi {
    use proptest::prelude::*;
    use sake::end::End;
    use sake::host::fake::{Behavior, FakeHost};
    use sake::run::{Options, run};
    use sake::win::gdi::surface::{Area, Depth, Layout, Quad, Rgb, from_raw, rop3, to_raw, uses_pattern, uses_source};
    use sake_testkit::{GDI, GDI_EXIT, GDI_GOLDEN};

    #[test]
    fn the_gdi_scenario_matches_windows() {
        let mut host = FakeHost::new(Behavior::default());
        let outcome = run(&mut host, GDI, Options::default());
        let stdout = String::from_utf8_lossy(host.stdout()).into_owned();
        assert_eq!(outcome.end, End::Exited { code: GDI_EXIT, exception: None }, "{stdout}");
        assert_eq!(stdout, String::from_utf8_lossy(GDI_GOLDEN));
        assert!(host.stderr().is_empty());
    }

    fn depth() -> impl Strategy<Value = Depth> {
        prop_oneof![Just(Depth::Indexed8), Just(Depth::Rgb555), Just(Depth::Rgb24), Just(Depth::Rgb32)]
    }

    fn rgb() -> impl Strategy<Value = Rgb> {
        any::<[u8; 3]>().prop_map(|[red, green, blue]| Rgb { red, green, blue })
    }

    fn palette() -> impl Strategy<Value = Vec<Quad>> {
        prop::collection::vec(any::<[u8; 4]>().prop_map(Quad::from_bytes), 1..20)
    }

    proptest! {
        #![proptest_config(ProptestConfig { cases: 256, ..ProptestConfig::default() })]

        /// 帯の中の画素 (x, y) は、DIB の先頭から (行 × 行の幅 + x × 画素のバイト数) にある。
        /// 行は上から下なら y、下から上なら 高さ - 1 - y。書いた値は同じ位置から読める。
        #[test]
        fn bands_follow_the_row_order(width in 1i32..20, rows in 1i32..12, top_down: bool, depth in depth(), cut in any::<(u8, u8)>(), x in 0u32..20, raw: u32) {
            let height = if top_down { rows.wrapping_neg() } else { rows };
            let layout = Layout::new(width, height, depth).unwrap();
            let bpp = u32::try_from(depth.bytes()).unwrap();
            prop_assert_eq!(layout.stride() % 4, 0);
            prop_assert!(layout.stride() >= layout.width().wrapping_mul(bpp));
            prop_assert!(layout.stride() < layout.width().wrapping_mul(bpp).wrapping_add(4));
            let rows = layout.height();
            let top = u32::from(cut.0).checked_rem(rows).unwrap();
            let bottom = top.wrapping_add(1).wrapping_add(u32::from(cut.1).checked_rem(rows.wrapping_sub(top)).unwrap());
            let band = layout.band(top, bottom).unwrap();
            let mut bytes = vec![0u8; usize::try_from(band.len).unwrap()];
            let x = x.checked_rem(layout.width()).unwrap();
            for y in top..bottom {
                let row = if top_down { y } else { rows.wrapping_sub(1).wrapping_sub(y) };
                let absolute = row.wrapping_mul(layout.stride()).wrapping_add(x.wrapping_mul(bpp));
                let inside = usize::try_from(absolute.wrapping_sub(band.offset)).unwrap();
                band.put(&mut bytes, x, y, raw).unwrap();
                let mask = if bpp == 4 { u32::MAX } else { (1u32 << bpp.wrapping_mul(8)).wrapping_sub(1) };
                prop_assert_eq!(band.get(&bytes, x, y), Some(raw & mask));
                let mut word = [0u8; 4];
                word[..depth.bytes()].copy_from_slice(&bytes[inside..inside.wrapping_add(depth.bytes())]);
                prop_assert_eq!(u32::from_le_bytes(word), raw & mask);
            }
            prop_assert!(band.get(&bytes, x, bottom).is_none());
            prop_assert!(band.get(&bytes, layout.width(), top).is_none());
            prop_assert!(layout.band(top, rows.wrapping_add(1)).is_none());
        }

        /// 一行の列 `left..right` の帯は、その列の画素のバイトだけを持ち (行の他の画素を含まない)、
        /// 行の全体の帯と同じ位置の同じ値を読み書きする。列の外の画素は帯の外。
        #[test]
        fn a_span_holds_only_its_columns(width in 1i32..20, rows in 1i32..12, top_down: bool, depth in depth(), y: u8, cut in any::<(u8, u8)>(), row_bytes in prop::collection::vec(any::<u8>(), 80)) {
            let height = if top_down { rows.wrapping_neg() } else { rows };
            let layout = Layout::new(width, height, depth).unwrap();
            let bpp = u32::try_from(depth.bytes()).unwrap();
            let y = u32::from(y).checked_rem(layout.height()).unwrap();
            let left = u32::from(cut.0).checked_rem(layout.width()).unwrap();
            let right = left.wrapping_add(1).wrapping_add(u32::from(cut.1).checked_rem(layout.width().wrapping_sub(left)).unwrap());
            let row = layout.band(y, y.wrapping_add(1)).unwrap();
            let span = layout.span(y, left, right).unwrap();
            prop_assert_eq!(span.len, right.wrapping_sub(left).wrapping_mul(bpp));
            prop_assert_eq!(span.offset, row.offset.wrapping_add(left.wrapping_mul(bpp)));
            let whole = &row_bytes[..usize::try_from(row.len).unwrap()];
            let start = usize::try_from(left.wrapping_mul(bpp)).unwrap();
            let part = &whole[start..start.wrapping_add(usize::try_from(span.len).unwrap())];
            for x in 0..layout.width() {
                let inside = (left..right).contains(&x);
                prop_assert_eq!(span.get(part, x, y), if inside { row.get(whole, x, y) } else { None }, "x {}", x);
            }
            prop_assert!(layout.span(y, left, left).is_none());
            prop_assert!(layout.span(y, left, layout.width().wrapping_add(1)).is_none());
        }

        /// 表せる色は往復で変わらず、どの色も一度丸めた後は変わらない。
        #[test]
        fn colors_round_trip(color in rgb(), depth in depth(), palette in palette()) {
            let raw = to_raw(color, depth, &palette).unwrap();
            let back = from_raw(raw, depth, &palette).unwrap();
            prop_assert_eq!(to_raw(back, depth, &palette), Some(raw));
            if matches!(depth, Depth::Rgb24 | Depth::Rgb32) {
                prop_assert_eq!(back, color);
            }
            prop_assert_eq!(Rgb::from_colorref(color.colorref()), Some(color));
        }

        /// 最も近い色は、色表のどの色よりも遠くない (同じ距離なら小さい番号)。
        #[test]
        fn the_nearest_color_is_nearest(color in rgb(), palette in palette()) {
            let distance = |quad: &Quad| {
                let d = |a: u8, b: u8| i64::from(a.abs_diff(b)).wrapping_mul(i64::from(a.abs_diff(b)));
                d(color.red, quad.red).wrapping_add(d(color.green, quad.green)).wrapping_add(d(color.blue, quad.blue))
            };
            let index = usize::try_from(color.nearest(&palette).unwrap()).unwrap();
            for (other, quad) in palette.iter().enumerate() {
                prop_assert!(distance(&palette[index]) < distance(quad) || (distance(&palette[index]) == distance(quad) && index <= other));
            }
        }

        /// 名前のある ROP は、その式と同じ。番号が転送元・ブラシを使うかは、その値を変えて結果が
        /// 変わるかと同じ (ビットごとの演算なので、全て 0 と全て 1 で全ての場合を尽くす)。
        #[test]
        fn rop3_matches_the_named_operations(p: u32, s: u32, d: u32, code: u8) {
            let named: [(u8, u32); 11] = [
                (0xCC, s), (0xEE, s | d), (0x88, s & d), (0x66, s ^ d), (0x33, !s), (0xF0, p),
                (0x5A, p ^ d), (0x55, !d), (0x00, 0), (0xFF, u32::MAX), (0xE2, d ^ (s & (p ^ d))),
            ];
            for (name, value) in named {
                prop_assert_eq!(rop3(name, p, s, d), value);
            }
            let all = [0u32, u32::MAX];
            prop_assert_eq!(uses_source(code), all.iter().any(|&a| all.iter().any(|&b| rop3(code, a, 0, b) != rop3(code, a, u32::MAX, b))));
            prop_assert_eq!(uses_pattern(code), all.iter().any(|&a| all.iter().any(|&b| rop3(code, 0, a, b) != rop3(code, u32::MAX, a, b))));
        }

        /// 矩形の重なりは、両方に含まれる点の集合と同じ。
        #[test]
        fn intersection_is_the_common_points(a in any::<[i8; 4]>(), b in any::<[i8; 4]>(), x: i8, y: i8) {
            let area = |[l, t, w, h]: [i8; 4]| Area::at(i64::from(l), i64::from(t), i64::from(w.unsigned_abs()), i64::from(h.unsigned_abs()));
            let (first, second) = (area(a), area(b));
            let (x, y) = (i64::from(x), i64::from(y));
            prop_assert_eq!(first.intersect(second).contains(x, y), first.contains(x, y) && second.contains(x, y));
            let (cx, cy) = (first.left.max(second.left), first.top.max(second.top));
            prop_assert_eq!(first.intersect(second).is_empty(), !(first.contains(cx, cy) && second.contains(cx, cy)));
        }
    }
}
