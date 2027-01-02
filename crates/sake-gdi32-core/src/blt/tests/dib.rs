//! ゲストのメモリの DIB の性質。

use sake_geom::Point;
use sake_winapi::guest::Va;

use super::*;
use crate::state::Dib;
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
    call(&mut Guest::sole(&mut memory))
}

/// 空の置き場と、別の画像を読んだ後の置き場の両方で読んだ画素 (同じでなければ試験を止める)。
fn pictured(source: &MemoryDib, guest: &mut Guest<'_>, columns: Cut, lines: Cut, dest: &Pixels) -> Result<Vec<u32>, Halt> {
    let mut fresh = Scanned::default();
    source.picture(guest, columns, lines, (dest, Placing::Copied), &mut fresh)?;
    let mut used = Scanned::default();
    let whole = Cut { from: 0, len: 6 };
    source.picture(guest, whole, whole, (dest, Placing::Copied), &mut used)?;
    source.picture(guest, columns, lines, (dest, Placing::Copied), &mut used)?;
    assert_eq!(used.pixels, fresh.pixels);
    Ok(fresh.pixels)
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
        let pixels = read(memory(seed, top_down), |guest| pictured(&source, guest, columns, lines, &dest));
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

proptest! {
    #![proptest_config(ProptestConfig::with_cases(500))]

    #[test]
    fn a_copy_preserves_all_four_bytes_and_the_row_order((left, right) in span(), (top, bottom) in span(), seed in any::<u32>(), top_down in any::<bool>()) {
        // 未使用の上位バイトも画素の一部。行の順だけが DIB の向きによって変わる。
        let values: Vec<_> = (0u32..36).map(|at| at.wrapping_mul(0x9e37_79b9).wrapping_add(seed)).collect();
        let bytes: BTreeMap<_, _> = (BITS..).zip(values.iter().flat_map(|raw| raw.to_le_bytes())).collect();
        let source = dib(top_down);
        let bitmap = Pixels::Guest(Dib { layout: source.layout, bits: Va::new(BITS), mapped: 0x1000, palette: Vec::new() });
        let dest = screen();
        let area = Area { left, top, right, bottom };
        let copied = read(bytes.clone(), |guest| source_pixels(&mut Fake::default(), guest, &bitmap, area, (&dest, Mix::Same, Placing::Copied)));
        let reused = read(bytes.clone(), |guest| source_pixels_into(&mut Fake::default(), guest, &bitmap, area, (&dest, Mix::Same, Placing::Copied), vec![7; 40]));
        prop_assert_eq!(&reused, &copied);
        let columns = Cut { from: u32::try_from(left).unwrap(), len: u32::try_from(right.saturating_sub(left)).unwrap() };
        let first = if top_down { top } else { 6i64.saturating_sub(bottom) };
        let lines = Cut { from: u32::try_from(first).unwrap(), len: u32::try_from(bottom.saturating_sub(top)).unwrap() };
        let stretched = read(bytes, |guest| pictured(&source, guest, columns, lines, &dest));
        let mut expected = Vec::new();
        for y in top..bottom {
            let row = if top_down { y } else { 5i64.saturating_sub(y) };
            for x in left..right {
                expected.push(*values.get(usize::try_from(row.saturating_mul(6).saturating_add(x)).unwrap()).unwrap());
            }
        }
        prop_assert_eq!(copied.as_ref(), Ok(&expected));
        prop_assert_eq!(stretched, copied);
    }

    #[test]
    fn overlapping_dibs_read_before_they_write(seed in any::<u32>(), source_up in any::<bool>(), target_up in any::<bool>(), dy in -5i64..6, left in 0i64..2, split in any::<bool>()) {
        // 二つの DIB は同じメモリを指す。向きが違うときは、読み出した行の順を逆にしてから書く。
        let values: Vec<_> = (0u32..36).map(|at| at.wrapping_mul(0x9e37_79b9).wrapping_add(seed)).collect();
        let bytes = (BITS..).zip(values.iter().flat_map(|raw| raw.to_le_bytes())).collect();
        let bitmap = |up| Dib { layout: dib(up).layout, bits: Va::new(BITS), mapped: 0x1000, palette: Vec::new() };
        let mut canvas = Fake::default();
        canvas.put(TARGET, Bitmap::Dib(bitmap(target_up)));
        let mut to = target(&canvas, &dc(TARGET)).unwrap();
        if split {
            to.clip = crate::surface::Region::rect(Area { left: 0, top: 0, right: 6, bottom: 3 });
            to.clip.add(Area { left: 0, top: 3, right: 6, bottom: 6 });
        }
        let from = Pixels::Guest(bitmap(source_up));
        let area = Area { left, top: 0, right: 6, bottom: 6 };
        let source = Source { pixels: &from, mix: Mix::Same, shift: (0, dy) };
        let (copied, actual) = read(bytes, |guest| {
            let count = blit(&mut canvas, guest, &to, area, source, (SRCCOPY, &Pattern::Solid(0)))?;
            Ok((count, guest.read::<144>(Va::new(BITS))?))
        }).unwrap();
        let location = |y: i64, x, up| {
            let line = if up { y } else { 5i64.saturating_sub(y) };
            usize::try_from(line.saturating_mul(6).saturating_add(x)).unwrap()
        };
        let mut expected = values.clone();
        let mut count = 0u64;
        for y in 0i64..6 {
            let row = y.saturating_add(dy);
            if (0..6).contains(&row) {
                for x in left..6 {
                    *expected.get_mut(location(y, x, target_up)).unwrap() = *values.get(location(row, x, source_up)).unwrap();
                    count = count.saturating_add(1);
                }
            }
        }
        prop_assert_eq!(copied, count);
        prop_assert_eq!(actual.as_chunks::<4>().0.iter().copied().map(u32::from_le_bytes).collect::<Vec<_>>(), expected);
    }
}
