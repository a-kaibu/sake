//! 論理パレット: CreatePalette・GetPaletteEntries・SelectPalette・RealizePalette と、GetObjectA のパレット。
//!
//! 全て Windows 実機 (guest/palette.golden、32 ビットの画面) で測った。項目は PALETTEENTRY の 4 バイトをそのまま
//! 持ち、peFlags (PC_RESERVED・PC_EXPLICIT・PC_NOCOLLAPSE と他の値) も変えない。32 ビットの画面では
//! RealizePalette は何も対応づけずに 0 を返す。

use kome::Resource;

use super::api::{read_guest, write_guest};
use super::{Hgdi, Object, Surface};
use crate::end::End;
use crate::win::api::{Api, At, api, unsupported};
use crate::win::error::WinError;
use crate::win::{Env, Reply, Windows, state};

/// 論理パレットの関数。
pub static APIS: [Api; 6] = [
    api!("gdi32", "CreateHalftonePalette", create_halftone_palette, 1),
    api!("gdi32", "CreatePalette", create_palette, 1),
    api!("gdi32", "GetPaletteEntries", get_palette_entries, 4),
    api!("gdi32", "SelectPalette", select_palette, 3),
    api!("gdi32", "RealizePalette", realize_palette, 1),
    api!("gdi32", "SetPaletteEntries", set_palette_entries, 4),
];

include!(concat!(env!("OUT_DIR"), "/palette_table.rs"));
/// LOGPALETTE の版。
const VERSION: u16 = 0x300;
/// 作れると測った項目の数の上限。
const MEASURED_MAX: u16 = 1025;
/// GetObjectA がパレットに書く大きさ (項目の数の WORD)。
const OBJECT_LEN: u32 = 2;
/// GetObjectA の大きさのうち、測ったものの上限。
const MEASURED_OBJECT: u32 = 124;

/// # 契約
/// - 前: なし
/// - 拒む: 1025 より多い項目なら `End`。オブジェクトが尽きれば `Limit(Objects)`
/// - 後: NULL は 0 と ERROR_INVALID_PARAMETER。見出しが読めなければ access violation (実機は検査しない — 専用プローブ)。項目が読めなければ 0。版が 0x300 でないか項目が 0 個なら 0 (最後のエラーは変えない)。他は項目をそのまま持つ論理パレットを作り、ハンドルを返す @test(the_palette_scenario_translated_matches_windows)
/// - 変える: env, win
/// - 失敗: 変えうる env, win — 最後のエラーを書くか access violation の答えを作る途中で止まる
fn create_palette(win: &mut Windows, env: &mut Env<'_>, at: At, [logical]: [u32; 1]) -> Result<Reply, End> {
    const API: &str = "CreatePalette";
    if logical == 0 {
        return win.fail(env, at.thread, WinError::INVALID_PARAMETER, 0);
    }
    // 実機 (専用プローブ): 4 バイトの見出しは検査なしで読む — 読めなければ access violation
    // (ページの境界に跨る見出しや 1 のポインタで潰れる)。項目の並びは読めなければ 0 を返す
    // (見出しだけ収まって項目が護られていると 0 — 例外は起きない)。
    let header = match crate::win::api::read_bytes::<4>(win, env, at, logical)? {
        Ok(bytes) => bytes,
        Err(reply) => return Ok(reply),
    };
    let [v0, v1, c0, c1] = header;
    let (version, count) = (u16::from_le_bytes([v0, v1]), u16::from_le_bytes([c0, c1]));
    if version != VERSION || count == 0 {
        return Ok(Reply::Return(0));
    }
    if count > MEASURED_MAX {
        return Err(unsupported(API, "1025 より多い項目"));
    }
    let Some(bytes) = read_guest(win, env, logical.wrapping_add(4), usize::from(count).saturating_mul(4))? else { return Ok(Reply::Return(0)) };
    let (words, _) = bytes.as_chunks::<4>();
    let entries: Vec<u32> = words.iter().map(|word| u32::from_le_bytes(*word)).collect();
    let handle = win.gdi.insert(Object::Palette(entries)).ok_or(End::Limit(Resource::Objects))?;
    Ok(Reply::Return(handle.0))
}

/// 番号の形式の色表 (DIB_PAL_COLORS) を RGB の色表に翻訳する。
///
/// # 契約
/// - 前: `bytes` は u16 の番号の並び
/// - 拒む: なし
/// - 後: それぞれ DC `dc` に選んであるパレットの、番号を大きさで割った剰余の項目の色 (membad プローブの dibpal — 大きさ 3 で番号 4 は項目 1・0xffff は項目 0)。パレットの無い DC なら `None`
pub(crate) fn translate_indices(win: &Windows, dc: u32, bytes: &[u8]) -> Option<Vec<super::surface::Quad>> {
    let entries = win.gdi.dc_ref(Hgdi(dc)).and_then(|state| win.gdi.palette(state.palette))?;
    if entries.is_empty() {
        return None;
    }
    Some(bytes
        .as_chunks::<2>()
        .0
        .iter()
        .map(|index| {
            let at = crate::guest::host_len(u32::from(u16::from_le_bytes(*index))).checked_rem(entries.len()).unwrap_or(0);
            let entry = entries.get(at).copied().unwrap_or(0);
            let [red, green, blue, _flags] = entry.to_le_bytes();
            super::surface::Quad { blue, green, red, reserved: 0 }
        })
        .collect())
}

/// 標準のパレット (DEFAULT_PALETTE) の 20 項目。halftone の先頭の 10 と末尾の 10 —
/// 実機で測定 (membad プローブの cdibpal.d*: 番号は項目数の剰余で引かれ、
/// 1 は赤み 0x80・9 は空色 0xf0caa6・10 はクリーム 0xf0fbff・15 は黄色)。
///
/// # 契約
/// - 前: なし
/// - 後: PALETTEENTRY を u32 にした 20 項目の並び
pub(crate) fn default_entries() -> Vec<u32> {
    let mut entries = HALFTONE[..10].to_vec();
    entries.extend_from_slice(&HALFTONE[246..]);
    entries
}

/// halftone のパレットの項目 (実機で測った 256 色 — htprobe)。PALETTEENTRY をそのまま u32 にした並び。
static HALFTONE: [u32; 256] = [0x0,0x80,0x8000,0x8080,0x800000,0x800080,0x808000,0xc0c0c0,0xc0dcc0,0xf0caa6,0x4330000,0x4000033,0x4330033,0x4333300,0x4161616,0x41c1c1c,0x4222222,0x4292929,0x4555555,0x44d4d4d,0x4424242,0x4393939,0x4807cff,0x45050ff,0x49300d6,0x4ffeccc,0x4c6d6ef,0x4d6e7e7,0x490a9ad,0x400ff33,0x4000066,0x4000099,0x40000cc,0x4003300,0x4003333,0x4003366,0x4003399,0x40033cc,0x40033ff,0x4006600,0x4006633,0x4006666,0x4006699,0x40066cc,0x40066ff,0x4009900,0x4009933,0x4009966,0x4009999,0x40099cc,0x40099ff,0x400cc00,0x400cc33,0x400cc66,0x400cc99,0x400cccc,0x400ccff,0x400ff66,0x400ff99,0x400ffcc,0x433ff00,0x4ff0033,0x4330066,0x4330099,0x43300cc,0x43300ff,0x4ff3300,0x4333333,0x4333366,0x4333399,0x43333cc,0x43333ff,0x4336600,0x4336633,0x4336666,0x4336699,0x43366cc,0x43366ff,0x4339900,0x4339933,0x4339966,0x4339999,0x43399cc,0x43399ff,0x433cc00,0x433cc33,0x433cc66,0x433cc99,0x433cccc,0x433ccff,0x433ff33,0x433ff66,0x433ff99,0x433ffcc,0x433ffff,0x4660000,0x4660033,0x4660066,0x4660099,0x46600cc,0x46600ff,0x4663300,0x4663333,0x4663366,0x4663399,0x46633cc,0x46633ff,0x4666600,0x4666633,0x4666666,0x4666699,0x46666cc,0x4669900,0x4669933,0x4669966,0x4669999,0x46699cc,0x46699ff,0x466cc00,0x466cc33,0x466cc99,0x466cccc,0x466ccff,0x466ff00,0x466ff33,0x466ff99,0x466ffcc,0x4cc00ff,0x4ff00cc,0x4999900,0x4993399,0x4990099,0x49900cc,0x4990000,0x4993333,0x4990066,0x49933cc,0x49900ff,0x4996600,0x4996633,0x4993366,0x4996699,0x49966cc,0x49933ff,0x4999933,0x4999966,0x4999999,0x49999cc,0x49999ff,0x499cc00,0x499cc33,0x466cc66,0x499cc99,0x499cccc,0x499ccff,0x499ff00,0x499ff33,0x499cc66,0x499ff99,0x499ffcc,0x499ffff,0x4cc0000,0x4990033,0x4cc0066,0x4cc0099,0x4cc00cc,0x4993300,0x4cc3333,0x4cc3366,0x4cc3399,0x4cc33cc,0x4cc33ff,0x4cc6600,0x4cc6633,0x4996666,0x4cc6699,0x4cc66cc,0x49966ff,0x4cc9900,0x4cc9933,0x4cc9966,0x4cc9999,0x4cc99cc,0x4cc99ff,0x4cccc00,0x4cccc33,0x4cccc66,0x4cccc99,0x4cccccc,0x4ccccff,0x4ccff00,0x4ccff33,0x499ff66,0x4ccff99,0x4ccffcc,0x4ccffff,0x4cc0033,0x4ff0066,0x4ff0099,0x4cc3300,0x4ff3333,0x4ff3366,0x4ff3399,0x4ff33cc,0x4ff33ff,0x4ff6600,0x4ff6633,0x4cc6666,0x4ff6699,0x4ff66cc,0x4cc66ff,0x4ff9900,0x4ff9933,0x4ff9966,0x4ff9999,0x4ff99cc,0x4ff99ff,0x4ffcc00,0x4ffcc33,0x4ffcc66,0x4ffcc99,0x4ffcccc,0x4ffccff,0x4ffff33,0x4ccff66,0x4ffff99,0x4ffffcc,0x46666ff,0x466ff66,0x466ffff,0x4ff6666,0x4ff66ff,0x4ffff66,0x42100a5,0x45f5f5f,0x4777777,0x4868686,0x4969696,0x4cbcbcb,0x4b2b2b2,0x4d7d7d7,0x4dddddd,0x4e3e3e3,0x4eaeaea,0x4f1f1f1,0x4f8f8f8,0xf0fbff,0xa4a0a0,0x808080,0xff,0xff00,0xffff,0xff0000,0xff00ff,0xffff00,0xffffff];

/// GDI の CreateHalftonePalette: 固定の 256 色のパレットを作る。
///
/// # 契約
/// - 前: なし
/// - 拒む: オブジェクトが尽きれば `Limit(Objects)`
/// - 後: 測った 256 色の論理パレットを作り、ハンドルを返す。DC は見ない
/// - 変える: win.gdi
/// - 失敗: 何も変えない
fn create_halftone_palette(win: &mut Windows, _env: &mut Env<'_>, _at: At, [_dc]: [u32; 1]) -> Result<Reply, End> {
    let handle = win.gdi.insert(Object::Palette(HALFTONE.to_vec())).ok_or(End::Limit(Resource::Objects))?;
    Ok(Reply::Return(handle.0))
}

/// # 契約
/// - 前: なし
/// - 拒む: パレットでない GDI のオブジェクト、NULL の出力先で 0 でない始め、項目の数より後の始め、書けない出力先なら `End`
/// - 後: GDI のオブジェクトでないハンドル (消したパレットなど) は 0 と ERROR_INVALID_HANDLE。出力先が NULL なら項目の数。他は `start` からの項目を `count` 個まで (項目の終わりまで) 書いてその数を返す。最後のエラーは変えない @test(the_palette_scenario_translated_matches_windows)
/// - 変える: env, win
/// - 失敗: 変えうる env — 書く途中で止まる
fn get_palette_entries(win: &mut Windows, env: &mut Env<'_>, at: At, [palette, start, count, out]: [u32; 4]) -> Result<Reply, End> {
    const API: &str = "GetPaletteEntries";
    let entries = match win.gdi.palette(Hgdi(palette)) {
        Some(entries) => entries,
        None if win.gdi.get(Hgdi(palette)).is_some() || win.gdi.is_stock(Hgdi(palette)) => return Err(unsupported(API, "パレットでない GDI のオブジェクト")),
        None => return win.fail(env, at.thread, WinError::INVALID_HANDLE, 0),
    };
    let total = u32::from(count_of(entries));
    if out == 0 {
        if start != 0 {
            return Err(unsupported(API, "出力先が NULL で 0 でない始め"));
        }
        return Ok(Reply::Return(total));
    }
    if start > total {
        return Err(unsupported(API, "項目の数より後の始め"));
    }
    let shown = count.min(total.saturating_sub(start));
    let end = start.saturating_add(shown);
    let mut bytes = Vec::new();
    for (entry, index) in entries.iter().zip(0u32..) {
        if index >= start && index < end {
            bytes.extend_from_slice(&entry.to_le_bytes());
        }
    }
    // 実機は書けない出力先をエラーを変えずに 0 で返す (membad プローブの palentries.out_ro)。
    if !write_guest(win, env, out, &bytes)? {
        return Ok(Reply::Return(0));
    }
    Ok(Reply::Return(shown))
}

/// # 契約
/// - 前: なし
/// - 拒む: DC でない、ウィンドウの DC、パレットでないなら `End`
/// - 後: DC の選ぶパレットを `palette` にし、前に選んでいたパレットを返す (bForceBackground に関わらず。最後のエラーは変えない) @test(the_palette_scenario_translated_matches_windows)
/// - 変える: env, win.gdi
/// - 失敗: 変えうる env — 最後のエラーを書く途中で止まる
fn select_palette(win: &mut Windows, env: &mut Env<'_>, at: At, [dc, palette, _]: [u32; 3]) -> Result<Reply, End> {
    const API: &str = "SelectPalette";
    // 実機は DC でないハンドルを ERROR_INVALID_HANDLE で 0 とする (membad プローブの selpalette.brush — 検査はパレットより先)。
    if win.gdi.dc_ref(Hgdi(dc)).is_none() {
        return win.fail(env, at.thread, WinError::INVALID_HANDLE, 0);
    }
    // 実機: NULL のパレットはエラーを変えずに 0 で返す (membad プローブの screen.selpal)。
    if palette == 0 {
        return Ok(Reply::Return(0));
    }
    if win.gdi.palette(Hgdi(palette)).is_none() {
        return Err(unsupported(API, "パレットでないハンドル"));
    }
    let state = win.gdi.dc_state_mut(Hgdi(dc)).ok_or(state("DC が無い"))?;
    if let Surface::Window(_) = state.surface {
        return Err(unsupported(API, "ウィンドウの DC"));
    }
    let old = state.palette;
    state.palette = Hgdi(palette);
    Ok(Reply::Return(old.0))
}

/// # 契約
/// - 前: なし
/// - 拒む: パレットでない GDI のオブジェクト、読めない項目なら `End`
/// - 後: GDI のオブジェクトでないハンドルは 0 と ERROR_INVALID_HANDLE。他は始めの位置から項目を書き換え、パレットの終わりまでに収まった数を返す (終わりを超える分は書かない)。最後のエラーは変えない @test(sake::gditext gditext::the_gditext_scenario_matches_windows)
/// - 変える: env, win
/// - 失敗: 変えうる env — 読むために借りる
fn set_palette_entries(win: &mut Windows, env: &mut Env<'_>, at: At, [palette, start, count, entries]: [u32; 4]) -> Result<Reply, End> {
    const API: &str = "SetPaletteEntries";
    if win.gdi.palette(Hgdi(palette)).is_none() {
        if win.gdi.get(Hgdi(palette)).is_some() || win.gdi.is_stock(Hgdi(palette)) {
            return Err(unsupported(API, "パレットでない GDI のオブジェクト"));
        }
        return win.fail(env, at.thread, WinError::INVALID_HANDLE, 0);
    }
    let total = u32::from(count_of(win.gdi.palette(Hgdi(palette)).unwrap_or(&[])));
    let shown = count.min(total.saturating_sub(start));
    let mut bytes = Vec::new();
    for index in 0..shown {
        let at_entry = entries.wrapping_add(index.wrapping_mul(4));
        let word = read_guest(win, env, at_entry, 4)?.ok_or(unsupported(API, "読めない項目"))?;
        bytes.push(u32::from_le_bytes(<[u8; 4]>::try_from(word.as_slice()).map_err(|_| unsupported(API, "読めない項目"))?));
    }
    let target = match win.gdi.get_mut(Hgdi(palette)) {
        Some(Object::Palette(entries)) => entries,
        _ => return Err(unsupported(API, "パレットでない GDI のオブジェクト")),
    };
    for (word, index) in bytes.iter().zip(0u32..) {
        let slot = crate::guest::host_len(start.wrapping_add(index));
        if let Some(cell) = target.get_mut(slot) {
            *cell = *word;
        }
    }
    Ok(Reply::Return(shown))
}

/// # 契約
/// - 前: なし
/// - 拒む: DC でない、ウィンドウの DC、既定でないビットマップを選んだメモリ DC なら `End`
/// - 後: 32 ビットの画面の DC と既定のビットマップのメモリ DC は、何も対応づけずに 0 を返す (最後のエラーは変えない) @test(the_palette_scenario_translated_matches_windows)
/// - 変える: env
/// - 失敗: 変えうる env — 最後のエラーを書く途中で止まる
fn realize_palette(win: &mut Windows, env: &mut Env<'_>, at: At, [dc]: [u32; 1]) -> Result<Reply, End> {
    const API: &str = "RealizePalette";
    // 実機は DC でないハンドルを ERROR_INVALID_HANDLE で 0xffffffff とする (membad プローブの realizepal.brush)。
    if win.gdi.dc_ref(Hgdi(dc)).is_none() {
        return win.fail(env, at.thread, WinError::INVALID_HANDLE, u32::MAX);
    }
    match win.gdi.dc_ref(Hgdi(dc)).map(|dc| dc.surface) {
        Some(Surface::Screen) => Ok(Reply::Return(0)),
        Some(Surface::Bitmap(bitmap)) if bitmap == win.gdi.default_bitmap() => Ok(Reply::Return(0)),
        Some(Surface::Bitmap(_)) => Err(unsupported(API, "既定でないビットマップを選んだメモリ DC")),
        Some(Surface::Window(_)) => Err(unsupported(API, "ウィンドウの DC")),
        None => Err(state("DC が無い")),
    }
}

/// GetObjectA のパレット: 項目の数を WORD で書く。
///
/// # 契約
/// - 前: なし
/// - 拒む: 124 より大きい大きさ、出力先が NULL で 0 と 2 でない大きさ、書けない出力先なら `End`
/// - 後: 出力先が NULL なら 2。大きさが 2 より小さければ何も書かずに 0。他は項目の数を WORD で書いて 2 (最後のエラーは変えない) @test(the_palette_scenario_translated_matches_windows)
/// - 変える: env
/// - 失敗: 変えうる env — 書く途中で止まる
pub(super) fn palette_object(win: &Windows, env: &mut Env<'_>, at: crate::win::api::At, entries: &[u32], size: u32, out: u32) -> Result<Reply, End> {
    const API: &str = "GetObjectA";
    if size > MEASURED_OBJECT {
        return Err(unsupported(API, "パレットに 124 より大きい大きさ"));
    }
    if out == 0 {
        if size != 0 && size != OBJECT_LEN {
            return Err(unsupported(API, "パレットの出力先が NULL で 0 と 2 でない大きさ"));
        }
        return Ok(Reply::Return(OBJECT_LEN));
    }
    if size < OBJECT_LEN {
        return Ok(Reply::Return(0));
    }
    if !write_guest(win, env, out, &count_of(entries).to_le_bytes())? {
        return win.fail(env, at.thread, crate::win::WinError::NOACCESS, 0);
    }
    Ok(Reply::Return(OBJECT_LEN))
}

/// 項目の数。作れる項目は 1025 個までなので u16 に収まる (収まらなければ u16 の最大で止まる)。
///
/// # 契約
/// - 前: なし
/// - 後: `entries` の長さ (u16 の最大で止まる) @test(the_palette_scenario_translated_matches_windows)
fn count_of(entries: &[u32]) -> u16 {
    entries.iter().fold(0, |count: u16, _| count.saturating_add(1))
}
