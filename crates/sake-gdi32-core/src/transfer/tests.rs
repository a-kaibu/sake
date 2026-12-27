use proptest::prelude::*;
use sake_geom::{Point, Size};
use sake_num::host_len;

use super::*;

fn area() -> impl Strategy<Value = Area> {
    (-60i64..60, -60i64..60, 0i64..40, 0i64..40).prop_map(|(left, top, width, height)| Area { left, top, right: left.saturating_add(width), bottom: top.saturating_add(height) })
}

fn holds(area: Area, x: i64, y: i64) -> bool {
    area.left <= x && x < area.right && area.top <= y && y < area.bottom
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(500))]

    /// 点と大きさの矩形はその大きさで、行の画素の数は幅。はみ出せば `None`。
    #[test]
    fn a_sized_area_has_that_size(x in -1000i64..1000, y in -1000i64..1000, width in 0i64..100, height in 0i64..100) {
        let area = sized_area(Point { x, y }, Size { width, height }).unwrap();
        prop_assert_eq!((area.left, area.top, area.right.saturating_sub(area.left), area.bottom.saturating_sub(area.top)), (x, y, width, height));
        prop_assert_eq!(row_len(area), usize::try_from(width).ok());
        prop_assert_eq!(sized_area(Point { x: i64::MAX, y }, Size { width: width.saturating_add(1), height }), None);
    }

    /// ずれは転送先の点を転送元の点にし、描く矩形はずらした先が範囲にある点だけ。
    #[test]
    fn a_blit_draws_only_what_the_source_has(area in area(), bounds in area(), to in (-30i64..30, -30i64..30), from in (-30i64..30, -30i64..30), x in -70i64..70, y in -70i64..70) {
        let shift = Move { to: Point { x: to.0, y: to.1 }, from: Point { x: from.0, y: from.1 } }.shift();
        prop_assert_eq!((to.0.saturating_add(shift.0), to.1.saturating_add(shift.1)), from);
        let drawn = Reach { area, bounds }.within(Point { x: shift.0, y: shift.1 });
        prop_assert_eq!(holds(drawn, x, y), holds(area, x, y) && holds(bounds, x.saturating_add(shift.0), y.saturating_add(shift.1)));
    }

    /// 範囲は始まりと長さで、走査線は範囲の下の端が一番下の順。
    #[test]
    fn a_cut_counts_from_its_start(from: u32, len: u32, at in 0u32..1000) {
        let cut = Cut { from, len };
        prop_assert_eq!(cut.range(), from.checked_add(len).map(|end| from..end));
        if let Some(line) = from.checked_add(len).and_then(|end| end.checked_sub(1)).and_then(|top| top.checked_sub(at)) {
            prop_assert_eq!(cut.from_top(line), Some(at));
        }
        let columns = Columns { left: i64::from(from), start: i64::from(len) };
        prop_assert_eq!(columns.source(i64::from(from).saturating_add(i64::from(at))), Some(i64::from(len).saturating_add(i64::from(at))));
    }

    /// 読む番地とバイト数は行と一行のバイト数の積で、収まらなければ `None`。
    #[test]
    fn dib_rows_are_contiguous(bits: u32, row: u32, count: u32, stride in 0u32..100_000) {
        let rows = DibRows { row, count, stride };
        let wide = u64::from(bits).saturating_add(u64::from(row).saturating_mul(u64::from(stride)));
        prop_assert_eq!(rows.address(bits), u32::try_from(wide).ok());
        prop_assert_eq!(rows.bytes(), u32::try_from(u64::from(count).saturating_mul(u64::from(stride))).ok().map(host_len));
    }

    /// 写す走査線は画像とバッファの両方に入り、答えはバッファの行数以下で、バッファの行は走査線の順 (上の行からなら逆)。
    #[test]
    fn scan_lines_stay_inside_the_buffer(ys in 0u32..100, height in 0u32..100, start in 0u32..100, lines in 0u32..100, line in 0u32..220, flipped: bool) {
        let buffer = Cut { from: start, len: lines };
        let scan = scan_lines(Cut { from: ys, len: height }, buffer);
        prop_assert!(scan.answer <= lines);
        let in_image = line >= ys && line.saturating_sub(ys) < height;
        let in_buffer = line >= start && line.saturating_sub(start) < lines;
        prop_assert_eq!(scan.first <= line && line < scan.end, in_image && in_buffer);
        let row = buffer_row(line, buffer, flipped);
        prop_assert_eq!(row.is_some(), in_buffer);
        if let Some(row) = row {
            let plain = line.saturating_sub(start);
            prop_assert_eq!(row, if flipped { lines.saturating_sub(1).saturating_sub(plain) } else { plain });
        }
    }

    /// GradientFill の並びは頂点が 16 バイトで番号が 4 バイト、HALFTONE は画素の数の上限まで。
    #[test]
    fn element_sizes_and_the_halftone_limit(count in 0u32..100_000, corners in 2u32..4, width in 0usize..10_000, height in 0usize..10_000) {
        prop_assert_eq!(vertex_bytes(count), host_len(count).saturating_mul(16));
        prop_assert_eq!(Elements { count, corners }.bytes(), host_len(count).saturating_mul(host_len(corners)).saturating_mul(4));
        prop_assert_eq!(halftone_fits(Size { width, height }), width.saturating_mul(height) <= HALFTONE_PIXELS);
    }
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(500))]

    /// 矩形の画素の数は幅と高さの積で、行の画素の範囲は一行の画素の数ずつ進む。
    #[test]
    fn cells_of_rows(area in area(), y in 0usize..100, from in 0usize..50, len in 0usize..50, width in 100usize..200) {
        let (w, h) = (area.right.saturating_sub(area.left), area.bottom.saturating_sub(area.top));
        prop_assert_eq!((width_of(area), height_of(area)), (w.unsigned_abs(), h.unsigned_abs()));
        prop_assert_eq!(cells(area), width_of(area).saturating_mul(height_of(area)));
        let columns = from..from.saturating_add(len);
        let start = y.saturating_mul(width);
        prop_assert_eq!(Grid(width).cells(y, columns), start.saturating_add(from)..start.saturating_add(from).saturating_add(len));
    }

    /// 覚える場所は 256 の中で、8 ビットの番号はそれぞれ別の場所。帯は画素の 4 倍のバイト数でちょうど埋まる。
    #[test]
    fn slots_and_full_bands(raw: u32, index: u8, len in 0u32..10_000) {
        prop_assert!(slot_of(raw) < 256);
        prop_assert_eq!(slot_of(u32::from(index)), usize::from(index));
        prop_assert!(fills_band(len.saturating_mul(4), u64::from(len)));
        prop_assert!(!fills_band(len.saturating_mul(4).saturating_add(1), u64::from(len)));
    }
}
