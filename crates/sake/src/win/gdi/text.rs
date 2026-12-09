//! テキストの計測: GetTextMetricsA と GetTextExtentPoint32A (guest/gditext.golden)。
//!
//! グリフは描けないが、既定のフォント (SYSTEM_FONT) の大きさと文字の幅は実機で測った。
//! 幅は文字ごとの和で、ASCII は 1 文字ずつ測った表、cp932 の 2 バイト文字 (lead byte に続く対) は
//! 一律 16、0x80-0xFF の単バイト (半角カナなど) も 1 バイトずつ測った表。高さは空でなければ
//! tmHeight の 18 (空なら 0)。制御文字 (0x00-0x1F・0x7F) と既定でないフォントは測っていないので拒む。

use super::api::{dc_of, read_guest, write_guest};
use super::Hgdi;
use crate::end::End;
use crate::win::api::{Api, At, api, unsupported};
use crate::win::error::WinError;
use crate::win::{Env, Reply, Windows};

/// テキストの計測の関数。
pub static APIS: [Api; 2] = [
    api!("gdi32", "GetTextMetricsA", get_text_metrics_a, 2),
    api!("gdi32", "GetTextExtentPoint32A", get_text_extent_point32_a, 4),
];

/// SYSTEM_FONT の番号。
const SYSTEM_FONT: u32 = 13;
/// 既定のフォントで測った高さと上がり・下がり・内外の行間・平均と最大の幅・太さ (この順)。
const METRICS: [u32; 8] = [18, 16, 2, 0, 2, 8, 16, 400];
/// 空でない文字列の高さ。
const HEIGHT: u32 = 18;
/// cp932 の lead byte の始まりと終わり 2 つ (0x81-0x9F と 0xE0-0xFC)。
const LEAD: [(u8, u8); 2] = [(0x81, 0x9F), (0xE0, 0xFC)];
/// 2 バイト文字の幅 (あ・亜・全角の Ａ・全角スペースなど測った全てで 16)。
const DOUBLE: u32 = 16;
/// 0x80 から 0xFF までの単バイトの幅 (ゲストが1バイトずつ測った。lead byte の単独は 16、半角カナは比例)。
const HI_WIDTHS: [u32; 128] = [
    5, 16, 16, 16, 16, 16, 16, 16, 16, 16, 16, 16, 16, 16, 16, 16,
    16, 16, 16, 16, 16, 16, 16, 16, 16, 16, 16, 16, 16, 16, 16, 16,
    8, 8, 7, 7, 6, 8, 9, 7, 7, 7, 7, 7, 8, 9, 7, 7,
    7, 10, 8, 9, 10, 9, 10, 8, 9, 10, 9, 9, 9, 8, 9, 9,
    9, 8, 9, 8, 7, 9, 9, 9, 10, 9, 10, 10, 8, 9, 10, 8,
    7, 10, 8, 9, 9, 11, 9, 9, 9, 11, 9, 9, 9, 9, 6, 5,
    16, 16, 16, 16, 16, 16, 16, 16, 16, 16, 16, 16, 16, 16, 16, 16,
    16, 16, 16, 16, 16, 16, 16, 16, 16, 16, 16, 16, 16, 8, 8, 8,
];
/// ASCII の 32 から 126 までの幅 (ゲストが1文字ずつ測った)。
const WIDTHS: [u32; 95] = [
    6, 7, 8, 8, 8, 13, 9, 5, 6, 6, 11, 11, 5, 11, 5, 5,
    8, 8, 8, 8, 8, 8, 8, 8, 8, 8, 6, 6, 8, 10, 8, 9,
    11, 11, 9, 11, 11, 7, 7, 11, 11, 5, 9, 9, 7, 13, 11, 11,
    7, 11, 8, 9, 7, 11, 9, 11, 7, 7, 8, 4, 9, 4, 5, 8,
    4, 8, 8, 8, 8, 9, 5, 8, 8, 3, 4, 7, 3, 11, 8, 9,
    8, 8, 6, 7, 5, 8, 7, 9, 7, 7, 7, 5, 3, 5, 5,
];

/// 既定のフォントが選ばれているか。
///
/// # 契約
/// - 前: `dc` は DC のハンドル
/// - 拒む: 既定のフォントでなければ `Unsupported`
/// - 後: なし
/// - 変える: なし
/// - 失敗: 何も変えない
fn default_font(win: &Windows, api: &'static str, dc: u32) -> Result<(), End> {
    let state = dc_of(win, api, dc)?;
    let stock = win.gdi.stock(SYSTEM_FONT).ok_or(crate::win::state("標準の SYSTEM_FONT"))?;
    if state.font != stock {
        return Err(unsupported(api, "既定でないフォント"));
    }
    Ok(())
}

/// # 契約
/// - 前: なし
/// - 拒む: NULL でも DC でもないハンドル、既定でないフォント、書けない出力先なら `End`
/// - 後: NULL の DC は ERROR_INVALID_HANDLE で FALSE。他は TEXTMETRICA の 60 バイトを書いて TRUE: 高さ 18・上がり 16・下がり 2・内の行間 0・外の行間 2・平均の幅 8・最大の幅 16・太さ 400、残りは 0 (残りは測っていない)。最後のエラーは変えない @test(sake::gditext gditext::the_gditext_scenario_matches_windows)
/// - 変える: env, win
/// - 失敗: 変えうる env — 最後のエラーを書く途中で止まる
fn get_text_metrics_a(win: &mut Windows, env: &mut Env<'_>, at: At, [dc, out]: [u32; 2]) -> Result<Reply, End> {
    const API: &str = "GetTextMetricsA";
    if dc == 0 {
        return win.fail(env, at.thread, WinError::INVALID_HANDLE, 0);
    }
    default_font(win, API, dc)?;
    let mut bytes = Vec::with_capacity(60);
    for word in METRICS {
        bytes.extend_from_slice(&word.to_le_bytes());
    }
    bytes.resize(60, 0);
    if !write_guest(win, env, out, &bytes)? {
        return Err(unsupported(API, "書けない出力先"));
    }
    Ok(Reply::Return(1))
}

/// # 契約
/// - 前: なし
/// - 拒む: NULL でも DC でもないハンドル、既定でないフォント、負の長さ、読めない文字列、制御文字 (0x00-0x1F・0x7F)、書けない出力先なら `End`
/// - 後: NULL の DC は ERROR_INVALID_HANDLEで FALSE。他は文字列の幅 (ASCII の幅の表の和。cp932 の lead byte と続くバイトの対は一律 16、0x80-0xFF の単バイトは測った表) と高さ (空でなければ 18、空なら 0) を SIZE に書いて TRUE。長さは `len` の文字まで。最後のエラーは変えない @test(sake::gditext gditext::the_gditext_scenario_matches_windows)
/// - 変える: env, win
/// - 失敗: 変えうる env — 最後のエラーを書く途中で止まる
fn get_text_extent_point32_a(win: &mut Windows, env: &mut Env<'_>, at: At, [dc, text, len, out]: [u32; 4]) -> Result<Reply, End> {
    const API: &str = "GetTextExtentPoint32A";
    if dc == 0 {
        return win.fail(env, at.thread, WinError::INVALID_HANDLE, 0);
    }
    default_font(win, API, dc)?;
    if len & 0x8000_0000 != 0 {
        return Err(unsupported(API, "負の長さ"));
    }
    let len = usize::try_from(len).unwrap_or_default();
    let mut width = 0u32;
    if len > 0 {
        let bytes = read_guest(win, env, text, len)?.ok_or(unsupported(API, "読めない文字列"))?;
        let mut at = 0usize;
        while at < len {
            let byte = bytes.get(at).copied().unwrap_or_default();
            if LEAD.iter().any(|&(lo, hi)| byte >= lo && byte <= hi) && at < len.saturating_sub(1) {
                width = width.wrapping_add(DOUBLE);
                at = at.saturating_add(2);
                continue;
            }
            width = width.wrapping_add(match byte {
                32..=126 => WIDTHS.get(usize::from(byte.wrapping_sub(32))).copied().unwrap_or_default(),
                0x80..=0xFF => HI_WIDTHS.get(usize::from(byte.wrapping_sub(0x80))).copied().unwrap_or_default(),
                _ => return Err(unsupported(API, "制御文字")),
            });
            at = at.saturating_add(1);
        }
    }
    let height = if len == 0 { 0 } else { HEIGHT };
    let mut size = Vec::with_capacity(8);
    size.extend_from_slice(&width.to_le_bytes());
    size.extend_from_slice(&height.to_le_bytes());
    if !write_guest(win, env, out, &size)? {
        return Err(unsupported(API, "書けない出力先"));
    }
    Ok(Reply::Return(1))
}
