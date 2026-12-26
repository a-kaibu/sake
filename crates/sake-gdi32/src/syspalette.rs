//! 画面の装置のパレットと、近い色、論理パレットの書き換え (gdi32 の `GetSystemPaletteEntries`・`GetSystemPaletteUse`・
//! `SetSystemPaletteUse`・`GetNearestColor`・`GetNearestPaletteIndex`・`AnimatePalette`・`ResizePalette`)。
//!
//! 全て Windows 実機 (guest/palsys.golden と guest/gdifault.golden、32 ビットの画面) で測った。画面にパレットは無いので、
//! 装置のパレットの数と使い方は 0 を返すが、項目は書く: 0 から 9 と 246 から 255 が標準のパレットの 20 色で、間は 0。

#[cfg(kani)]
mod proofs;

use sake_num::{Absent, OrAbsent};
use sake::win::args::{Color, DataLength, Hdc, Hpalette, Number};
use super::colorref::{BLACK, ColorRef, Kind, entry};
use super::surface::{Depth, Quad, Rgb};
use super::{Bitmap, Format, Gdi, Hgdi, Object, Surface};
use sake::end::End;
use sake::guest::Va;
use sake::win::Reply;
use sake::win::abi::{self, Guest};
use sake::win::api::{Api, FALSE, TRUE, api};
use crate::cases::Gdi32Case;
use sake::win::ctx::Ctx;
use sake::win::error::WinError;

/// 装置のパレットと近い色の関数。
pub static APIS: [Api; 7] = [
    api!(Gdi32, "GetSystemPaletteEntries", get_system_palette_entries),
    api!(Gdi32, "GetSystemPaletteUse", get_system_palette_use),
    api!(Gdi32, "SetSystemPaletteUse", set_system_palette_use),
    api!(Gdi32, "GetNearestColor", get_nearest_color),
    api!(Gdi32, "GetNearestPaletteIndex", get_nearest_palette_index),
    api!(Gdi32, "AnimatePalette", animate_palette),
    api!(Gdi32, "ResizePalette", resize_palette),
];

/// CLR_INVALID。
const CLR_INVALID: u32 = 0xFFFF_FFFF;
/// 装置のパレットの項目の数。
const SYSTEM_ENTRIES: u32 = 256;
/// 装置のパレットの後ろの標準の色の最初の番号。
const SYSTEM_TAIL: u32 = 246;
/// PC_RESERVED: AnimatePalette が書き換えてよい項目。
const PC_RESERVED: u32 = 0x0100_0000;
/// ResizePalette の項目の数の上限。
const MOST_ENTRIES: u32 = 1024;
/// 標準のパレットの、最も近い色に選ばれない項目 (画面が 8 ビットのときに替わりうる 4 色)。
const UNFIXED: std::ops::RangeInclusive<u32> = 8..=11;

/// 装置のパレットの `index` 番目の項目。
///
/// # 契約
/// - 後: 0 から 9 は標準のパレットの同じ番号、246 から 255 は標準のパレットの後ろの 10 色、他は 0 @kani(gdi_system_palette) @test(sake::guests palsys::the_default_host_matches_windows)
/// - 変える: なし
///
/// 篩型で絞らない: 番号はどの値でも (無い番号は 0)
fn system_entry(index: u32) -> u32 {
    let at = if index >= SYSTEM_TAIL { index.wrapping_sub(SYSTEM_TAIL).wrapping_add(10) } else if index < 10 { index } else { return 0 };
    super::palette::DEFAULT_ENTRIES.get(sake::guest::host_len(at)).copied().absent(Absent::PastEnd, 0)
}

/// # 契約
/// - 拒む: NULL でない書けない出力先 (Windows で測っていない) なら `End`
/// - 後: 出力先が NULL でなければ、`start` から 256 の手前までの `count` 個の項目を書く。返す値は常に 0。NULL の DC だけは ERROR_INVALID_HANDLE も書く @test(sake::guests palsys::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdi>, (Hdc, Number, DataLength, Va)) -> Result<Reply, End>)]
fn get_system_palette_entries(ctx: &mut Ctx<'_, '_, Gdi>, (dc, start, count, out): (Hdc, Number, DataLength, Va)) -> Result<Reply, End> {
    let mut bytes = Vec::new();
    for index in start.0..start.0.saturating_add(count.0).min(SYSTEM_ENTRIES) {
        bytes.extend_from_slice(&system_entry(index).to_le_bytes());
    }
    if out.get() != 0 && !bytes.is_empty() {
        abi::write_bytes(ctx.core().process, ctx.env(), out, &bytes).or_unsupported("GetSystemPaletteEntries", Gdi32Case::UnwritableOut)?;
    }
    if dc.0 == 0 {
        return ctx.fail(WinError::INVALID_HANDLE, 0);
    }
    Ok(Reply::Return(0))
}

/// SYSPAL_ERROR: 画面が装置のパレットを持たない (GetDeviceCaps の RASTERCAPS に RC_PALETTE が無い)。
const NO_PALETTE: u32 = 0;

/// # 契約
/// - 拒む: なし
/// - 後: 0 (パレットのない画面。NULL の DC でも同じ)。最後のエラーは変えない @test(sake::guests palsys::the_default_host_matches_windows)
/// - 変える: なし
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdi>, (Hdc,)) -> Result<Reply, End>)]
const fn get_system_palette_use(_: &mut Ctx<'_, '_, Gdi>, (_,): (Hdc,)) -> Result<Reply, End> {
    Ok(Reply::Return(NO_PALETTE))
}

/// # 契約
/// - 拒む: なし
/// - 後: 0 (パレットのない画面。どの値でも、NULL の DC でも同じ)。最後のエラーは変えない @test(sake::guests palsys::the_default_host_matches_windows)
/// - 変える: なし
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdi>, (Hdc, Number)) -> Result<Reply, End>)]
const fn set_system_palette_use(_: &mut Ctx<'_, '_, Gdi>, (_, _): (Hdc, Number)) -> Result<Reply, End> {
    Ok(Reply::Return(NO_PALETTE))
}

/// DC の画素の形式。
#[derive(Clone, Copy, Debug)]
enum Depths<'a> {
    /// 色をそのまま持てる (24 ビットと 32 ビット)。
    True,
    /// 16 ビットの形式。
    High(Depth),
    /// 色表の番号。
    Table(&'a [Quad]),
}

/// 論理パレットの項目が `entries` の DC の、COLORREF `color` に最も近い、画素の形式 `depths` で表せる色。
///
/// # 契約
/// - 後: 直の色は、色表の形式なら最も近い色表の色、他はそのまま。PALETTEINDEX の色は 16 ビットの形式なら 5 か 6 ビットへ丸めて戻した色、他は直の色と同じ。DIBINDEX は色表の色 (無い番号は色表の最初の色)、色表の無い形式では下の 24 ビットの色 @test(sake::guests palsys::the_default_host_matches_windows)
/// - 変える: なし
///
/// 篩型で絞らない: 色はどの値でも (種類は [`ColorRef::kind`] が全ての値を分ける)
fn nearest_color(color: u32, entries: &[u32], depths: Depths<'_>) -> Rgb {
    let kind = ColorRef::new(color).kind();
    let wanted = match kind {
        Kind::Rgb(color) => color,
        Kind::Palette(index) => entry(entries, index),
        Kind::Table(index, color) => return match depths {
            Depths::Table(table) => table.get(usize::from(index)).or(table.first()).map(|quad| quad.rgb()).absent(Absent::Empty, BLACK),
            Depths::True | Depths::High(_) => color,
        },
    };
    match depths {
        Depths::Table(table) => wanted.nearest(table).and_then(|index| table.get(sake::guest::host_len(index))).map(|quad| quad.rgb()).absent(Absent::Empty, BLACK),
        Depths::High(depth) if matches!(kind, Kind::Palette(_)) => super::surface::to_raw(wanted, depth, &[]).and_then(|raw| super::surface::from_raw(raw, depth, &[])).absent(Absent::OutOfRange, wanted),
        Depths::True | Depths::High(_) => wanted,
    }
}

/// # 契約
/// - 拒む: 色表が空の 8 ビット以下の DIB なら `End`
/// - 後: DC でなければ CLR_INVALID、他は [`nearest_color`] の COLORREF。画面とウィンドウは 32 ビット、既定のビットマップは白黒。最後のエラーは変えない @test(sake::guests palsys::the_default_host_matches_windows)
/// - 変える: なし
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdi>, (Hdc, Color)) -> Result<Reply, End>)]
fn get_nearest_color(ctx: &mut Ctx<'_, '_, Gdi>, (dc, color): (Hdc, Color)) -> Result<Reply, End> {
    let gdi = ctx.dll();
    let Some(current) = gdi.dc_ref(Hgdi(dc.0)) else {
        return Ok(Reply::Return(CLR_INVALID));
    };
    let depths = match current.surface {
        Surface::Screen | Surface::Window(_) | Surface::Frame(_) => Depths::True,
        Surface::Bitmap(bitmap) => match gdi.bitmap(bitmap) {
            Some(Bitmap::Dib(dib)) => match dib.layout.depth() {
                Depth::Rgb24 | Depth::Rgb32 => Depths::True,
                depth @ (Depth::Rgb555 | Depth::Rgb565) => Depths::High(depth),
                Depth::Indexed1 | Depth::Indexed4 | Depth::Indexed8 => Depths::Table(&dib.palette),
            },
            Some(Bitmap::Artwork(_)) => Depths::True,
            Some(Bitmap::Device(device)) if device.format == Format::Screen => Depths::True,
            Some(Bitmap::Default | Bitmap::Device(_)) | None => Depths::Table(&super::device::MONO_TABLE),
        },
    };
    let missing = match depths {
        Depths::Table(table) => table.is_empty(),
        Depths::True | Depths::High(_) => false,
    };
    if missing {
        return Err(sake::win::api::unsupported("GetNearestColor", Gdi32Case::DibEmptyColorTable));
    }
    let entries = gdi.selected_palette(current.palette)?;
    Ok(Reply::Return(nearest_color(color.0, entries, depths).colorref()))
}

/// 項目 `entries` のうち色 `wanted` に最も近いものの番号。`standard` は標準のパレットか。
///
/// # 契約
/// - 拒む: 選べる項目が無ければ `None`
/// - 後: 赤・緑・青の差の二乗の和が最も小さく、同じなら最も小さい番号 (項目の印は見ない)。標準のパレットでは 8 から 11 を選ばない @kani(gdi_nearest_entry) @test(sake::guests palsys::the_default_host_matches_windows)
/// - 変える: なし
///
/// 篩型で絞らない: 色はどの値でも (比べるだけ)
fn nearest_entry(entries: &[u32], wanted: Rgb, standard: bool) -> Option<u32> {
    let mut best = None;
    for (word, index) in entries.iter().zip(0u32..) {
        if standard && UNFIXED.contains(&index) {
            continue;
        }
        let [red, green, blue, _] = word.to_le_bytes();
        let square = |a: u8, b: u8| u32::from(a.abs_diff(b)).saturating_mul(u32::from(a.abs_diff(b)));
        let distance = square(red, wanted.red).saturating_add(square(green, wanted.green)).saturating_add(square(blue, wanted.blue));
        if best.is_none_or(|(least, _)| distance < least) {
            best = Some((distance, index));
        }
    }
    best.map(|(_, index)| index)
}

/// # 契約
/// - 拒む: なし
/// - 後: 論理パレットの、色に最も近い項目の番号。直の色と PALETTEINDEX (このパレットの項目の色) 以外は黒に近い項目。パレットでなければ CLR_INVALID。最後のエラーは変えない @test(sake::guests palsys::the_default_host_matches_windows)
/// - 変える: なし
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdi>, (Hpalette, Color)) -> Result<Reply, End>)]
fn get_nearest_palette_index(ctx: &mut Ctx<'_, '_, Gdi>, (palette, color): (Hpalette, Color)) -> Result<Reply, End> {
    let gdi = ctx.dll();
    let Some(entries) = gdi.palette(Hgdi(palette.0)) else {
        return Ok(Reply::Return(CLR_INVALID));
    };
    let wanted = match ColorRef::new(color.0).kind() {
        Kind::Rgb(color) | Kind::Table(_, color) => color,
        Kind::Palette(index) => entry(entries, index),
    };
    let standard = Hgdi(palette.0) == Gdi::default_palette();
    Ok(Reply::Return(nearest_entry(entries, wanted, standard).absent(Absent::Empty, CLR_INVALID)))
}

/// 作った論理パレットの項目 (標準のパレットは変えられない)。
#[flux_rs::spec(fn(&mut Gdi, u32) -> Option<&mut Vec<u32>>)]
fn made_palette(gdi: &mut Gdi, palette: u32) -> Option<&mut Vec<u32>> {
    if gdi.is_stock(Hgdi(palette)) {
        return None;
    }
    match gdi.get_mut(Hgdi(palette)) {
        Some(Object::Palette(entries, _)) => Some(entries),
        _ => None,
    }
}

/// 項目 `target` の `start` 番目からを、`words` の色に替える。
///
/// # 契約
/// - 後: PC_RESERVED の印のある項目だけが、対応する `words` の値になる @kani(gdi_palette_animated) @test(sake::guests palsys::the_default_host_matches_windows)
/// - 変える: target
///
/// 篩型で絞らない: 番号はどの値でも (無い項目は飛ばす)
#[flux_rs::spec(fn(&mut [u32], usize, &[[u8; 4]]))]
fn animated(target: &mut [u32], start: usize, words: &[[u8; 4]]) {
    for (slot, word) in target.iter_mut().skip(start).zip(words) {
        if *slot & PC_RESERVED != 0 {
            *slot = u32::from_le_bytes(*word);
        }
    }
}

/// # 契約
/// - 拒む: NULL でない読めない項目 (Windows で測っていない) なら `End`
/// - 後: 作ったパレットの `start` からの `count` 個 (終わりまで) のうち PC_RESERVED の項目だけを、印ごと `entries` の同じ順の項目にして TRUE。始めが終わり以後、0 個、NULL の項目、作ったパレットでないハンドルは FALSE。最後のエラーは変えない @test(sake::guests palsys::the_default_host_matches_windows) @test(sake::guests gdifault::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 読むために借りる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdi>, (Hpalette, Number, DataLength, Va)) -> Result<Reply, End>)]
fn animate_palette(ctx: &mut Ctx<'_, '_, Gdi>, (palette, start, count, entries): (Hpalette, Number, DataLength, Va)) -> Result<Reply, End> {
    let Some(total) = made_palette(ctx.dll_mut(), palette.0).map(|entries| entries.len()) else {
        return Ok(Reply::Return(FALSE));
    };
    let shown = sake::guest::host_len(count.0).min(total.saturating_sub(sake::guest::host_len(start.0)));
    if shown == 0 || entries.get() == 0 {
        return Ok(Reply::Return(FALSE));
    }
    let len = shown.saturating_mul(4);
    let bytes = abi::read_vec(ctx.core().process, ctx.env(), entries, len).or_unsupported("AnimatePalette", Gdi32Case::UnreadableItem)?;
    if let Some(target) = made_palette(ctx.dll_mut(), palette.0) {
        animated(target, sake::guest::host_len(start.0), bytes.as_chunks::<4>().0);
    }
    Ok(Reply::Return(TRUE))
}

/// 論理パレットの項目 `entries` の数を `count` にする。
///
/// # 契約
/// - 後: 0 か上限を超える数なら変えずに偽。他は数を `count` にして、増えた項目を 0 にして真 @kani(gdi_palette_resized) @test(sake::guests palsys::the_default_host_matches_windows)
/// - 変える: entries
///
/// 篩型で絞らない: 数はどの値でも (上限を超えれば断る)
#[flux_rs::spec(fn(&mut Vec<u32>, u32) -> bool)]
fn resized(entries: &mut Vec<u32>, count: u32) -> bool {
    if count == 0 || count > MOST_ENTRIES {
        return false;
    }
    entries.resize(sake::guest::host_len(count), 0);
    true
}

/// # 契約
/// - 拒む: なし
/// - 後: 作ったパレットを 1 から 1024 個にして (増えた項目は 0) TRUE。他の数と、作ったパレットでないハンドルは変えずに FALSE。最後のエラーは変えない @test(sake::guests palsys::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdi>, (Hpalette, DataLength)) -> Result<Reply, End>)]
fn resize_palette(ctx: &mut Ctx<'_, '_, Gdi>, (palette, count): (Hpalette, DataLength)) -> Result<Reply, End> {
    let Some(entries) = made_palette(ctx.dll_mut(), palette.0) else {
        return Ok(Reply::Return(FALSE));
    };
    Ok(Reply::Return(if resized(entries, count.0) { TRUE } else { FALSE }))
}
