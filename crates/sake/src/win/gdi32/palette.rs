//! 論理パレット: CreatePalette・GetPaletteEntries・SelectPalette・RealizePalette と、GetObjectA のパレット。
//!
//! 全て Windows 実機 (guest/palette.golden、32 ビットの画面) で測った。項目は PALETTEENTRY の 4 バイトをそのまま
//! 持ち、peFlags (PC_RESERVED・PC_EXPLICIT・PC_NOCOLLAPSE と他の値) も変えない。32 ビットの画面では
//! RealizePalette は何も対応づけずに 0 を返す。

use crate::guest::Va;
use crate::win::abi::{self, Guest};
use kome::Resource;

use super::{Hgdi, Object, Surface};
use crate::end::End;
use crate::win::api::{Api, At, api, unsupported};
use crate::win::error::WinError;
use crate::win::{Env, Reply, Windows};

/// 論理パレットの関数。
pub static APIS: [Api; 5] = [
    api!("gdi32", "CreatePalette", create_palette),
    api!("gdi32", "GetPaletteEntries", get_palette_entries),
    api!("gdi32", "SelectPalette", select_palette),
    api!("gdi32", "RealizePalette", realize_palette),
    api!("gdi32", "SetPaletteEntries", set_palette_entries),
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
/// - 拒む: 読めない LOGPALETTE、1025 より多い項目なら `End`。オブジェクトが尽きれば `Limit(Objects)`
/// - 後: NULL は 0 と ERROR_INVALID_PARAMETER。版が 0x300 でないか項目が 0 個なら 0 (最後のエラーは変えない)。他は項目をそのまま持つ論理パレットを作り、ハンドルを返す @test(the_palette_scenario_translated_matches_windows)
/// - 変える: env, win.gdi32
/// - 失敗: 変えうる env — 最後のエラーを書く途中で止まる
fn create_palette(win: &mut Windows, env: &mut Env<'_>, at: At, [logical]: [u32; 1]) -> Result<Reply, End> {
    const API: &str = "CreatePalette";
    if logical == 0 {
        return win.fail(env, at.thread, WinError::INVALID_PARAMETER, 0);
    }
    let header = abi::read_vec(win.core.process, env, Va::new(logical), 4).or_unsupported(API, "読めない LOGPALETTE")?;
    let [v0, v1, c0, c1] = <[u8; 4]>::try_from(header.as_slice()).map_err(|_| unsupported(API, "読めない LOGPALETTE"))?;
    let (version, count) = (u16::from_le_bytes([v0, v1]), u16::from_le_bytes([c0, c1]));
    if version != VERSION || count == 0 {
        return Ok(Reply::Return(0));
    }
    if count > MEASURED_MAX {
        return Err(unsupported(API, "1025 より多い項目"));
    }
    let bytes = abi::read_vec(win.core.process, env, Va::new(logical.wrapping_add(4)), usize::from(count).saturating_mul(4)).or_unsupported(API, "読めない LOGPALETTE")?;
    let (words, _) = bytes.as_chunks::<4>();
    let entries: Vec<u32> = words.iter().map(|word| u32::from_le_bytes(*word)).collect();
    let handle = win.gdi32.insert(Object::Palette(entries)).ok_or(End::Limit(Resource::Objects))?;
    Ok(Reply::Return(handle.0))
}

/// # 契約
/// - 前: なし
/// - 拒む: パレットでない GDI のオブジェクト、NULL の出力先で 0 でない始め、項目の数より後の始め、書けない出力先なら `End`
/// - 後: GDI のオブジェクトでないハンドル (消したパレットなど) は 0 と ERROR_INVALID_HANDLE。出力先が NULL なら項目の数。他は `start` からの項目を `count` 個まで (項目の終わりまで) 書いてその数を返す。最後のエラーは変えない @test(the_palette_scenario_translated_matches_windows)
/// - 変える: env
/// - 失敗: 変えうる env — 書く途中で止まる
fn get_palette_entries(win: &mut Windows, env: &mut Env<'_>, at: At, [palette, start, count, out]: [u32; 4]) -> Result<Reply, End> {
    const API: &str = "GetPaletteEntries";
    let entries = match win.gdi32.palette(Hgdi(palette)) {
        Some(entries) => entries,
        None if win.gdi32.get(Hgdi(palette)).is_some() || win.gdi32.is_stock(Hgdi(palette)) => return Err(unsupported(API, "パレットでない GDI のオブジェクト")),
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
    abi::write_bytes(win.core.process, env, Va::new(out), &bytes).or_unsupported(API, "書けない出力先")?;
    Ok(Reply::Return(shown))
}

/// # 契約
/// - 前: なし
/// - 拒む: DC でない、ウィンドウの DC、パレットでないなら `End`
/// - 後: DC の選ぶパレットを `palette` にし、前に選んでいたパレットを返す (bForceBackground に関わらず。最後のエラーは変えない) @test(the_palette_scenario_translated_matches_windows)
/// - 変える: win.gdi32
/// - 失敗: 何も変えない
fn select_palette(win: &mut Windows, _: &mut Env<'_>, _: At, [dc, palette, _]: [u32; 3]) -> Result<Reply, End> {
    const API: &str = "SelectPalette";
    if win.gdi32.palette(Hgdi(palette)).is_none() {
        return Err(unsupported(API, "パレットでないハンドル"));
    }
    let state = win.gdi32.dc_state_mut(Hgdi(dc)).ok_or(unsupported(API, "DC でないハンドル"))?;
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
    if win.gdi32.palette(Hgdi(palette)).is_none() {
        if win.gdi32.get(Hgdi(palette)).is_some() || win.gdi32.is_stock(Hgdi(palette)) {
            return Err(unsupported(API, "パレットでない GDI のオブジェクト"));
        }
        return win.fail(env, at.thread, WinError::INVALID_HANDLE, 0);
    }
    let total = u32::from(count_of(win.gdi32.palette(Hgdi(palette)).unwrap_or(&[])));
    let shown = count.min(total.saturating_sub(start));
    let mut bytes = Vec::new();
    for index in 0..shown {
        let at_entry = entries.wrapping_add(index.wrapping_mul(4));
        let word = abi::read_vec(win.core.process, env, Va::new(at_entry), 4).or_unsupported(API, "読めない項目")?;
        bytes.push(u32::from_le_bytes(<[u8; 4]>::try_from(word.as_slice()).map_err(|_| unsupported(API, "読めない項目"))?));
    }
    let target = match win.gdi32.get_mut(Hgdi(palette)) {
        Some(Object::Palette(entries)) => entries,
        _ => return Err(unsupported(API, "パレットでない GDI のオブジェクト")),
    };
    for (word, index) in bytes.iter().zip(0u32..) {
        let slot = usize::try_from(start.wrapping_add(index)).unwrap_or(usize::MAX);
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
/// - 変える: なし
/// - 失敗: 何も変えない
fn realize_palette(win: &mut Windows, _: &mut Env<'_>, _: At, [dc]: [u32; 1]) -> Result<Reply, End> {
    const API: &str = "RealizePalette";
    match win.gdi32.dc_ref(Hgdi(dc)).map(|dc| dc.surface) {
        Some(Surface::Screen) => Ok(Reply::Return(0)),
        Some(Surface::Bitmap(bitmap)) if bitmap == win.gdi32.default_bitmap() => Ok(Reply::Return(0)),
        Some(Surface::Bitmap(_)) => Err(unsupported(API, "既定でないビットマップを選んだメモリ DC")),
        Some(Surface::Window(_)) => Err(unsupported(API, "ウィンドウの DC")),
        None => Err(unsupported(API, "DC でないハンドル")),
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
pub(super) fn palette_object(win: &Windows, env: &mut Env<'_>, entries: &[u32], size: u32, out: u32) -> Result<Reply, End> {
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
    abi::write_bytes(win.core.process, env, Va::new(out), &count_of(entries).to_le_bytes()).or_unsupported(API, "書けない出力先")?;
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
