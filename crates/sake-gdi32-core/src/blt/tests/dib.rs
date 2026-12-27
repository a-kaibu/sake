//! ゲストのメモリの DIB の性質。

use sake_geom::Point;

use super::*;
use crate::transfer::{Cut, scan_lines};

const BITS: u32 = 0x1000;

/// 画素 (x, y) (画像の上の行が 0) の値が [`at`] の 6x6 の 32 ビットの DIB のメモリ。`top_down` は上の行から並ぶ。
fn memory(seed: u32, top_down: bool) -> BTreeMap<u32, u8> {
    let rows: Vec<i64> = if top_down { (0..6).collect() } else { (0..6).rev().collect() };
    let bytes = rows.into_iter().flat_map(|y| (0..6).flat_map(move |x| at(x, y, seed).to_le_bytes()));
    (BITS..).zip(bytes).collect()
}

fn header(height: i32, bits: u16) -> [u8; INFO_HEADER] {
    let mut header = [0; INFO_HEADER];
    let words = [40, 6, height.cast_unsigned(), 1 | u32::from(bits) << 16];
    for (slot, word) in header.as_chunks_mut::<4>().0.iter_mut().zip(words) {
        *slot = word.to_le_bytes();
    }
    header
}

fn dib(top_down: bool) -> MemoryDib {
    let layout = dib_form(&header(if top_down { -6 } else { 6 }, 32), 0).expect("形").layout;
    MemoryDib { layout, palette: Vec::new(), bits: BITS }
}

fn screen() -> Pixels {
    Pixels::Device { bitmap: TARGET, layout: Layout::new(sake_raster::geom::Size { width: 6, height: 6 }, Depth::Rgb32).expect("並び"), format: Format::Screen }
}

fn read<T>(mut memory: BTreeMap<u32, u8>, call: impl FnOnce(&mut Guest<'_>) -> Result<T, Halt>) -> Result<T, Halt> {
    let process = ProcessId::saved(1, NonZeroU32::MIN, InstanceId::new(1));
    call(&mut Guest::new(&mut memory, process))
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(32))]

    #[test]
    fn a_header_form_depends_on_the_bit_count(bits in any::<u16>(), usage in 0u32..2) {
        let form = dib_form(&header(6, bits), usage);
        prop_assert_eq!(form.is_ok(), usage == 0 && matches!(bits, 8 | 24 | 32));
        if let Ok(form) = form {
            prop_assert_eq!(form.colors, if bits == 8 { 256 } else { 0 });
        }
    }

    #[test]
    fn a_picture_is_the_asked_rectangle_from_the_top((left, right) in span(), (top, bottom) in span(), seed in any::<u32>(), top_down in any::<bool>()) {
        let columns = Cut { from: u32::try_from(left).expect("列"), len: u32::try_from(right.saturating_sub(left)).expect("幅") };
        let lines = Cut { from: u32::try_from(top).expect("行"), len: u32::try_from(bottom.saturating_sub(top)).expect("高さ") };
        let source = dib(top_down);
        let dest = screen();
        let pixels = read(memory(seed, top_down), |guest| source.picture(guest, columns, lines, &dest, Placing::Copied));
        // 行はメモリの先頭から数えるので、下から並ぶ DIB の行 0 は画像の下。
        let first = if top_down { top } else { 6i64.saturating_sub(bottom) };
        let wanted: Vec<u32> = (first..first.saturating_add(bottom.saturating_sub(top))).flat_map(|y| (left..right).map(move |x| at(x, y, seed))).collect();
        prop_assert_eq!(pixels, Ok(wanted));
    }

    #[test]
    fn scan_lines_copy_the_image_where_it_is_put(x in 0i64..3, y in 0i64..3, seed in any::<u32>(), under in any::<u32>(), start in 0u32..3, lines in 1u32..5) {
        let asked = Cut { from: 0, len: 6 };
        let buffer = Cut { from: start, len: lines };
        let scans = Scans { to: Point { x, y }, width: 3, column: 1, asked, buffer, lines: scan_lines(asked, buffer) };
        // バッファの行 j は走査線 start+j (画像の下から)。
        let memory: BTreeMap<u32, u8> = (BITS..).zip((start..start.saturating_add(lines)).flat_map(|line| (0..6).flat_map(move |column| at(column, 5i64.saturating_sub(i64::from(line)), seed).to_le_bytes()))).collect();
        let mut canvas = canvas(0, under);
        let to = target(&canvas, &dc(TARGET)).expect("描ける DC");
        let source = dib(false);
        let copied = read(memory, |guest| source.copy(&mut canvas, guest, &to, scans));
        let area = Area { left: x, top: y.saturating_add(6i64.saturating_sub(i64::from(start.saturating_add(lines).min(6)))), right: x.saturating_add(3), bottom: y.saturating_add(6i64.saturating_sub(i64::from(start))) };
        let drawn = Area { bottom: area.bottom.min(6), ..area };
        let count = 3i64.saturating_mul(drawn.bottom.saturating_sub(drawn.top).max(0));
        prop_assert_eq!(copied, Ok(u64::try_from(count).unwrap_or(0)));
        let pick = |px: i64, py: i64, _| at(px.saturating_sub(x).saturating_add(1), py.saturating_sub(y), seed);
        prop_assert_eq!(colors(&canvas, TARGET), expected(drawn, under, pick));
    }
}
