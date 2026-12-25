//! GDI と DIB (guest/gdi.c と sake::win::gdi32::surface)。
//!
//! - 縦断シナリオ: 偽のホストで、ゲストの出力が Windows 実機 (`guest/gdi.golden`) と同じ。
//! - 画素の規則の性質試験: 行の帯の位置は単純な模型 (向き・行の幅) と同じ、色の変換は表せる
//!   色で往復する、最も近い色は全ての色より遠くない、三項の ROP は名前のある ROP の式と同じ。

#[cfg(test)]
#[path = "common/machine_fonts.rs"]
mod machine_fonts;

#[cfg(test)]
mod gdi {
    use super::machine_fonts::with_machine_fonts;
    use proptest::prelude::*;
    use sake::end::End;
    use sake_host_fake::{Behavior, FakeHost};
    use sake::run::Options;
    use sake::win::gdi32::surface::{Area, Depth, Layout, Quad, Region, Rgb, from_raw, rop3, to_raw, uses_pattern, uses_source};
    use sake_testkit::{GDI, GDI_EXIT, GDI_GOLDEN};

    #[test]
    fn the_gdi_scenario_matches_windows() {
        let mut host = FakeHost::new(Behavior::default());
        let outcome = host.run(GDI, Options::default());
        let stdout = String::from_utf8_lossy(host.stdout()).into_owned();
        assert_eq!(outcome.end, End::Exited { code: GDI_EXIT, exception: None }, "{stdout}");
        assert_eq!(stdout, String::from_utf8_lossy(GDI_GOLDEN));
        assert!(host.stderr().is_empty());
    }

    /// 長さ 0 の成功は、メモリ DC と計測した標準フォントの両方を満たすときだけ。
    #[test]
    fn zero_text_requires_memory_dc_and_measured_stock_font() {
        use sake::end::Unsupported;
        use sake::host::Control;
        use sake::mem::Backings;
        use sake::run::Program;
        use sake::win::api::{Call, Dll, find};
        use sake::win::cases::Gdi32Case;
        use sake::win::{Env, Reply, Windows};
        use sake_guestmem::region::VecRegion;
        use std::collections::BTreeMap;

        let options = Options::default();
        let mut host = FakeHost::new(Behavior::default());
        let (mut kernel, _keeper) = kome::Kernel::new(host.begin(), options.limits).expect("カーネル");
        let mut backings = Backings::new(&mut kernel, options.limits.backing_bytes()).expect("実体");
        let mut region = VecRegion::default();
        let mut outgoing = BTreeMap::new();
        let mut drawn = sake::host::Drawn::default();
        let mut outputs = Vec::new();
        let mut env = Env::new(&mut kernel, &mut backings, &mut region, &mut host, &mut outgoing, &mut drawn, &mut outputs);
        let program = Program::exe(sake_testkit::GDITEXTZERO);
        let image = sake::pe::parse::<u32>(program.exe).expect("試験の PE");
        let mut windows = Windows::start(&mut env, sake::win::Executable::Flat(Box::new(image)), program, options).expect("試験のプロセス");
        let thread = env.kernel.ready_thread(0).expect("最初のスレッド");

        let mut call = |dll, name: &str, args: &[u32]| {
            let api = find(dll, name).expect("API の行");
            (api.call.0)(&mut windows, &mut env, &Call { thread, eip: 0, args })
        };
        let returned = |result| match result {
            Ok(Reply::Return(value)) => value,
            other => panic!("値を返さなかった: {other:?}"),
        };
        let memory = returned(call(Dll::Gdi32, "CreateCompatibleDC", &[0]));
        let screen = returned(call(Dll::User32, "GetDC", &[0]));
        let system = returned(call(Dll::Gdi32, "GetStockObject", &[13])); // SYSTEM_FONT
        let other = returned(call(Dll::Gdi32, "GetStockObject", &[11])); // ANSI_FIXED_FONT
        assert_ne!(system, other);
        assert_eq!(returned(call(Dll::Gdi32, "GetCurrentObject", &[screen, 6])), system);
        assert_eq!(returned(call(Dll::Gdi32, "SelectObject", &[memory, other])), system);
        assert_eq!(returned(call(Dll::Gdi32, "GetCurrentObject", &[memory, 6])), other);

        // 作ったばかりの DC の既定のビットマップへの描画は、画素を残さずに TRUE (guest/defdraw.golden)。
        assert_eq!(returned(call(Dll::Gdi32, "TextOutA", &[memory, 3, 2, 0, 0])), 1);
        let bitmap = returned(call(Dll::Gdi32, "CreateCompatibleBitmap", &[screen, 4, 4]));
        assert_ne!(returned(call(Dll::Gdi32, "SelectObject", &[memory, bitmap])), 0);

        // 実機の結果は仮定せず、今の Sake が扱わない二つの範囲を確認する。
        let expected = End::Unsupported(Unsupported::Api { api: "TextOutA", case: Gdi32Case::DrawNonMemoryFont.into() });
        let actual = [memory, screen].map(|dc| call(Dll::Gdi32, "TextOutA", &[dc, 3, 2, 0, 0]));
        assert!(actual.iter().all(|result| result.as_ref().err() == Some(&expected)), "{actual:?}");
    }

    /// 機械の書体を深い面で使った跡は、実機と同じに浅い面に残る。仮名を描いた後の跡は実機でも前の使い方で変わるので、
    /// 送り幅は答え、前後の隙間だけを断る。
    #[test]
    fn machine_font_traces_match_windows_until_kana_is_drawn() {
        use sake::end::Unsupported;
        use sake::run::{CodePage, Program};
        use sake::win::cases::Gdi32Case;
        use sake_testkit::{TEXTFADE, TEXTFADE_GOLDEN};

        let mut host = FakeHost::new(Behavior::default());
        let options = Options { code_page: CodePage::Western, ..Options::default() };
        let outcome = with_machine_fonts(|fonts| Ok(host.run(Program::from(TEXTFADE).with_fonts(fonts), options))).unwrap();
        assert_eq!(outcome.end, End::Unsupported(Unsupported::Api { api: "GetCharABCWidthsW", case: Gdi32Case::UnsettledSmoothing.into() }));
        let stdout = host.stdout();
        assert!(stdout.ends_with(b"\r\nt 12289: 16 |"), "{}", String::from_utf8_lossy(stdout));
        assert!(TEXTFADE_GOLDEN.starts_with(stdout));
    }

    /// kikizake GDI.ROP3.TRUTH / NOSRC。全 256 番号で 8 通りの入力を各ビットに並べる。
    #[test]
    fn exhaustive_rop3_truth_table() {
        for code in 0u8..=255 {
            let truth = u32::from_le_bytes([code; 4]);
            assert_eq!(rop3(code, 0xf0f0_f0f0, 0xcccc_cccc, 0xaaaa_aaaa), truth);
            let changes = |bit| (0..8).any(|i| (truth >> i) & 1u32 != (truth >> (i ^ bit)) & 1u32);
            assert_eq!(uses_source(code), changes(2));
            assert_eq!(uses_pattern(code), changes(4));
        }
    }

    /// 1bpp/4bpp の DIB は、バイトの上位ビットから画素を詰め、隣の画素と行の詰め物を変えない。
    #[test]
    fn indexed_pixels_start_at_the_high_bits_of_each_byte() {
        for (bits, width, positions, values, packed) in [
            (1, 9, [0, 7, 8], [1, 1, 1], [0x81, 0x80]),
            (4, 3, [0, 1, 2], [0xA, 0xB, 0xC], [0xAB, 0xC0]),
        ] {
            let depth = Depth::from_bits(bits).unwrap();
            let layout = Layout::new(width, -1, depth).unwrap();
            assert_eq!(layout.stride(), 4);
            let row = layout.band(0, 1).unwrap();
            let mut bytes = [0, 0, 0x55, 0x55];
            for (x, value) in positions.into_iter().zip(values) {
                row.put(&mut bytes, x, 0, value).unwrap();
            }
            let [first, next] = packed;
            assert_eq!(bytes, [first, next, 0x55, 0x55]);
            for (x, value) in positions.into_iter().zip(values) {
                assert_eq!(row.get(&bytes, x, 0), Some(value));
            }
        }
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

        /// 行の読み書きは、画素ごとの読み書きと同じ値・同じバイト。帯の外の列と行、空の列、足りないバイト列は拒む。
        #[test]
        fn rows_are_their_pixels(width in 1i32..40, rows in 1i32..8, top_down: bool, depth in prop::sample::select(vec![Depth::Indexed1, Depth::Indexed4, Depth::Indexed8, Depth::Rgb555, Depth::Rgb565, Depth::Rgb24, Depth::Rgb32]), y: u8, cut in any::<(u8, u8)>(), one_row: bool, fill in prop::collection::vec(any::<u8>(), 1280), raws in prop::collection::vec(any::<u32>(), 40)) {
            let layout = Layout::new(width, if top_down { rows.wrapping_neg() } else { rows }, depth).unwrap();
            let y = u32::from(y).checked_rem(layout.height()).unwrap();
            let left = u32::from(cut.0).checked_rem(layout.width()).unwrap();
            let right = left.wrapping_add(1).wrapping_add(u32::from(cut.1).checked_rem(layout.width().wrapping_sub(left)).unwrap());
            let band = if one_row { layout.span(y, left, right) } else { layout.band(0, layout.height()) }.unwrap();
            let mut bytes = fill[..usize::try_from(band.len).unwrap()].to_vec();
            let mut row = vec![7; 3];
            band.read_row(&bytes, y, left..right, &mut row).unwrap();
            prop_assert_eq!(&row, &(left..right).map(|x| band.get(&bytes, x, y).unwrap()).collect::<Vec<_>>());
            let raws = &raws[..row.len()];
            let mut each = bytes.clone();
            for (x, raw) in (left..right).zip(raws) {
                band.put(&mut each, x, y, *raw).unwrap();
            }
            band.write_row(&mut bytes, y, left, raws).unwrap();
            prop_assert_eq!(&bytes, &each);
            prop_assert!(band.read_row(&bytes, y, left..left, &mut row).is_none());
            prop_assert!(band.write_row(&mut bytes, y, left, &[]).is_none());
            prop_assert!(band.read_row(&bytes, layout.height(), left..right, &mut row).is_none());
            prop_assert!(band.read_row(&bytes, y, left..layout.width().wrapping_add(9), &mut row).is_none());
            prop_assert!(band.write_row(&mut bytes, layout.height(), left, raws).is_none());
            prop_assert!(band.read_row(&[], y, left..right, &mut row).is_none());
            prop_assert_eq!(bytes, each);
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

        /// BI_RGB の 1・4・8・16・24・32bpp を毎回確かめる。1・4bpp は画素をバイトに詰め、
        /// 16bpp の 5-6-5 はビット数だけでなく BI_BITFIELDS のマスクを必要とする。
        /// 色表の 4 バイトは並びのまま戻り、生の色の幅の外のビットは見ない。
        #[test]
        fn depths_name_their_bits(bits: u16, quad: [u8; 4], raw: u32, high: u32) {
            // Win32 GDI: Bitmap Header Types / BITMAPINFOHEADER (dd183376).
            let formats = [
                (1, Depth::Indexed1, 0, true), (4, Depth::Indexed4, 0, true),
                (8, Depth::Indexed8, 1, false), (16, Depth::Rgb555, 2, false),
                (24, Depth::Rgb24, 3, false), (32, Depth::Rgb32, 4, false),
            ];
            let expected = formats.iter().find_map(|&(count, depth, _, _)| (count == bits).then_some(depth));
            prop_assert_eq!(Depth::from_bits(bits), expected);
            for (bits, depth, bytes, packed) in formats {
                prop_assert_eq!(Depth::from_bits(bits), Some(depth));
                prop_assert_eq!((depth.bits(), depth.bytes(), depth.packed()), (bits, bytes, packed));
            }
            prop_assert_eq!((Depth::Rgb565.bits(), Depth::Rgb565.bytes(), Depth::Rgb565.packed()), (16, 2, false));
            prop_assert_eq!(Quad::from_bytes(quad).bytes(), quad);
            prop_assert_eq!(from_raw(raw, Depth::Rgb32, &[]), from_raw((raw & 0x00FF_FFFF) | (high << 24), Depth::Rgb32, &[]));
            prop_assert_eq!(from_raw(raw & 0x7FFF, Depth::Rgb555, &[]), from_raw((raw & 0x7FFF) | 0x8000, Depth::Rgb555, &[]));
        }

        /// 領域は足した矩形の点の和で、矩形は互いに重ならない。重なり・囲む矩形・平行移動・引き算も
        /// 点の集合のとおり。
        #[test]
        fn regions_hold_exactly_their_points(parts in prop::collection::vec(any::<[i8; 4]>(), 0..5), cut: [i8; 4], (dx, dy) in (-20i64..20, -20i64..20)) {
            let area = |[l, t, w, h]: [i8; 4]| Area::at(i64::from(l / 4), i64::from(t / 4), i64::from(w.unsigned_abs() / 8), i64::from(h.unsigned_abs() / 8));
            let areas: Vec<Area> = parts.iter().map(|part| area(*part)).collect();
            let cut = area(cut);
            let mut region = Region::rect(Area::at(0, 0, 0, 0));
            prop_assert!(region.is_empty() && region.bounds().is_none());
            for each in &areas {
                region.add(*each);
            }
            let other = Region::rect(cut);
            let pieces = cut.subtract(areas.first().copied().unwrap_or(cut));
            prop_assert!(pieces.len() <= 4);
            let mut any = false;
            let (mut low_x, mut low_y, mut high_x, mut high_y) = (i64::MAX, i64::MAX, i64::MIN, i64::MIN);
            let intersection = region.intersect(cut);
            let common = region.intersect_region(&other);
            let mut removed = region.clone();
            removed.remove(cut);
            let shifted = region.offset(dx, dy);
            let shifted_cut = cut.shift(dx, dy);
            for y in -40i64..60 {
                for x in -40i64..60 {
                    let inside = areas.iter().any(|each| each.contains(x, y));
                    prop_assert_eq!(region.contains(x, y), inside);
                    prop_assert!(region.areas().iter().filter(|each| each.contains(x, y)).count() <= 1);
                    prop_assert_eq!(intersection.contains(x, y), inside && cut.contains(x, y));
                    prop_assert_eq!(removed.areas().iter().filter(|each| each.contains(x, y)).count(), usize::from(inside && !cut.contains(x, y)));
                    prop_assert_eq!(common.contains(x, y), inside && cut.contains(x, y));
                    let (tx, ty) = (x.wrapping_add(dx), y.wrapping_add(dy));
                    prop_assert_eq!(shifted_cut.contains(tx, ty), cut.contains(x, y));
                    prop_assert_eq!(shifted.contains(tx, ty), inside);
                    let first = areas.first().copied().unwrap_or(cut);
                    prop_assert_eq!(pieces.iter().filter(|piece| piece.contains(x, y)).count(), usize::from(cut.contains(x, y) && !first.contains(x, y)));
                    if inside {
                        any = true;
                        (low_x, low_y, high_x, high_y) = (low_x.min(x), low_y.min(y), high_x.max(x), high_y.max(y));
                    }
                }
            }
            prop_assert_eq!(region.is_empty(), !any);
            let bounds = region.bounds();
            prop_assert_eq!(bounds.map(|b| (b.left, b.top, b.right, b.bottom)), any.then(|| (low_x, low_y, high_x.wrapping_add(1), high_y.wrapping_add(1))));
            prop_assert_eq!(Region::rect(cut).is_empty(), cut.is_empty());
        }

        /// BITMAPINFOHEADER の大きさ: 幅は正、高さは 0 でなく (負なら上から下)、全体が 32 ビットに収まる。
        #[test]
        fn layouts_refuse_what_they_cannot_hold(width in -4i32..40, height in -40i32..40, depth in depth()) {
            match Layout::new(width, height, depth) {
                Some(layout) => {
                    prop_assert!(width > 0 && height != 0);
                    prop_assert_eq!((layout.width(), layout.height(), layout.depth()), (width.unsigned_abs(), height.unsigned_abs(), depth));
                    prop_assert_eq!(layout.bytes(), layout.stride().wrapping_mul(layout.height()));
                    let bounds = layout.bounds();
                    prop_assert_eq!((bounds.left, bounds.top, bounds.right, bounds.bottom), (0, 0, i64::from(width), i64::from(height.unsigned_abs())));
                    let first = layout.band(0, 1).unwrap();
                    prop_assert_eq!(first.offset, if height < 0 { 0 } else { layout.stride().wrapping_mul(layout.height().wrapping_sub(1)) });
                }
                None => prop_assert!(width <= 0 || height == 0),
            }
            prop_assert!(Layout::new(i32::MAX, i32::MAX, depth).is_none());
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
