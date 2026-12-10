//! テキストの計測: GetTextMetricsA と GetTextExtentPoint32A (guest/gditext.golden)。
//!
//! グリフは描けないが、既定のフォント (SYSTEM_FONT) の大きさと文字の幅は実機で測った。
//! 幅は文字ごとの和で、ASCII は 1 文字ずつ測った表、cp932 の 2 バイト文字 (lead byte に続く対) は
//! 一律 16、0x80-0xFF の単バイト (半角カナなど) も 1 バイトずつ測った表。高さは空でなければ
//! tmHeight の 18 (空なら 0)。制御文字 (0x00-0x1F・0x7F) と既定でないフォントは測っていないので拒む。

use super::api::{dc_ref_of, read_guest, write_guest};
use super::Hgdi;
use crate::end::End;
use crate::win::api::{Api, At, api, unsupported};
use crate::win::error::WinError;
use crate::win::{Env, Reply, Windows};

/// テキストの計測の関数。
pub static APIS: [Api; 7] = [
    api!("gdi32", "GetTextMetricsA", get_text_metrics_a, 2),
    api!("gdi32", "GetTextExtentPoint32A", get_text_extent_point32_a, 4),
    api!("gdi32", "GetCharWidth32A", get_char_width32_a, 4),
    api!("gdi32", "GetCharABCWidthsA", get_char_abc_widths_a, 4),
    api!("gdi32", "GetTextExtentExPointA", get_text_extent_ex_point_a, 7),
    api!("gdi32", "GetTextFaceA", get_text_face_a, 3),
    api!("gdi32", "GetGlyphOutlineA", get_glyph_outline_a, 7),
];

/// SYSTEM_FONT の番号。
const SYSTEM_FONT: u32 = 13;
/// 既定のフォントで測った高さと上がり・下がり・内外の行間・平均と最大の幅・太さ・overhang・digitized aspect (この順)。
const METRICS: [u32; 11] = [18, 16, 2, 0, 2, 8, 16, 400, 0, 96, 96];
/// 既定のフォントの TEXTMETRICA のバイト部: first, last, default, break, italic, underlined, struck out, pitch/family, charset。
const METRIC_BYTES: [u8; 9] = [0x20, 0xff, 0x80, 0x20, 0, 0, 0, 1, 0x80];

/// TEXTMETRICA の実測した書き込み形式。x86/x64 の構造体は 56 バイトだが、Windows は構造体の
/// 末尾の padding を書かず、11 個の LONG (44 バイト) と 9 個の BYTE の 53 バイトだけを書く。
///
/// # 契約
/// - 前: なし
/// - 後: 11 個の LONG と 9 個の BYTE の 53 バイト @test(sake::gditext gditext::the_gditext_scenario_matches_windows)
/// - 変える: なし
/// - 失敗: 何も変えない
fn textmetrica_bytes(longs: [i64; 11], tail: [u8; 9]) -> Vec<u8> {
    let mut bytes = Vec::with_capacity(53);
    for word in longs {
        bytes.extend_from_slice(&i32::try_from(word).unwrap_or(0).to_le_bytes());
    }
    bytes.extend_from_slice(&tail);
    bytes
}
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


/// 1 バイトの幅。制御文字 (0x00-0x1F・0x7F) は `None`。
///
/// # 契約
/// - 前: なし
/// - 拒む: なし
/// - 後: ASCII は測った表、0x80-0xFF は測った表 (lead byte の単独は 16)、制御文字は `None` @test(sake::gditext gditext::the_gditext_scenario_matches_windows)
/// - 変える: なし
/// - 失敗: 何も変えない
fn byte_width(byte: u8) -> Option<u32> {
    match byte {
        32..=126 => WIDTHS.get(usize::from(byte.wrapping_sub(32))).copied(),
        0x80..=0xFF => HI_WIDTHS.get(usize::from(byte.wrapping_sub(0x80))).copied(),
        _ => None,
    }
}

/// lead byte か (cp932 の 0x81-0x9F と 0xE0-0xFC)。
///
/// # 契約
/// - 前: なし
/// - 後: lead byte なら true
/// - 変える: なし
/// - 失敗: 何も変えない
fn is_lead(byte: u8) -> bool {
    LEAD.iter().any(|&(lo, hi)| byte >= lo && byte <= hi)
}

/// 文字の番号の幅 (GetCharWidth32A・GetCharABCWidthsA の番号)。測った形でなければ `None`。
///
/// # 契約
/// - 前: なし
/// - 拒む: なし
/// - 後: 1 バイトの番号はそのバイトの幅、cp932 の lead byte と trail byte (0x40-0x7E・0x80-0xFC) の対は 16。制御文字と他は `None` @test(sake::gditext gditext::the_gditext_scenario_matches_windows)
/// - 変える: なし
/// - 失敗: 何も変えない
fn charcode_width(code: u32) -> Option<u32> {
    if code < 0x100 {
        return byte_width(u8::try_from(code).unwrap_or_default());
    }
    if code > 0xffff {
        return None;
    }
    let [lo, hi, ..] = code.to_le_bytes();
    let trail = matches!(lo, 0x40..=0x7E | 0x80..=0xFC);
    if is_lead(hi) && trail {
        return Some(DOUBLE);
    }
    None
}

/// DC に選んだフォントがメモリのフォントなら、(読んだフォントと論理フォント) の写し。
///
/// # 契約
/// - 前: なし
/// - 拒む: なし
/// - 後: メモリのフォントに対応づいていれば写し、なければ `None` @test(sake::gdifont gdifont::the_gdifont_scenario_matches_windows)
pub(super) fn memfont_of(win: &Windows, dc: u32) -> Option<(super::ttf::Ttf, super::font::Font)> {
    let state = win.gdi.dc_ref(Hgdi(dc))?;
    let object = win.gdi.get(state.font)?;
    let super::Object::Font(logical, super::Life::Live) = object else {
        return None;
    };
    if logical.memfont == 0 {
        return None;
    }
    let index = usize::try_from(logical.memfont.checked_sub(1)?).ok()?;
    let (_, ttf) = win.gdi.memfonts.get(index)?;
    Some((ttf.clone(), *logical))
}

/// 文字の間隔を足した幅: 負でも 1 を残す (幅 0 の文字は 0 のまま)。
///
/// # 契約
/// - 前: なし
/// - 後: 間隔を足した幅
pub(super) fn memfont_extra(w: i64, extra: i64) -> i64 {
    w.checked_add(extra).unwrap_or(w).max(w.min(1))
}

/// メモリフォントの 1 文字の幅 (ASCII のバイトから。太字なら 1 を足したもの)。
///
/// # 契約
/// - 前: なし
/// - 拒む: 大きさが決まらなければ `None`
/// - 後: 文字の幅
fn memfont_width(ttf: &super::ttf::Ttf, logical: &super::font::Font, byte: u8) -> Option<i64> {
    super::textfont::width(ttf, logical, u32::from(byte))
}

/// 既定のフォントが選ばれているか。
///
/// # 契約
/// - 前: `dc` は DC のハンドル
/// - 拒む: 既定のフォントでなければ `Unsupported`
/// - 後: なし
/// - 変える: なし
/// - 失敗: 何も変えない
fn default_font(win: &Windows, api: &'static str, dc: u32) -> Result<(), End> {
    let state = dc_ref_of(win, api, dc)?;
    let stock = win.gdi.stock(SYSTEM_FONT).ok_or(crate::win::state("標準の SYSTEM_FONT"))?;
    if state.font != stock {
        return Err(unsupported(api, "既定でないフォント"));
    }
    Ok(())
}

/// # 契約
/// - 前: なし
/// - 拒む: NULL でも DC でもないハンドル、既定でないフォント、書けない出力先なら `End`
/// - 後: NULL の DC は ERROR_INVALID_HANDLE で FALSE。他は TEXTMETRICA の 53 バイトを書いて TRUE: 11 個の LONG と 9 個の BYTE。構造体の末尾の padding (3 バイト) は書かない。最後のエラーは変えない @test(sake::gditext gditext::the_gditext_scenario_matches_windows)
/// - 変える: env, win
/// - 失敗: 変えうる env — 最後のエラーを書く途中で止まる
fn get_text_metrics_a(win: &mut Windows, env: &mut Env<'_>, at: At, [dc, out]: [u32; 2]) -> Result<Reply, End> {
    const API: &str = "GetTextMetricsA";
    if dc == 0 {
        return win.fail(env, at.thread, WinError::INVALID_HANDLE, 0);
    }
    if let Some((ttf, logical)) = memfont_of(win, dc) {
        let m = super::textfont::metrics(&ttf, &logical).ok_or(unsupported(API, "大きさの決まらないフォント"))?;
        let italic = u8::try_from(m[8]).unwrap_or(0);
        let longs = [m[0], m[1], m[2], m[3], m[4], m[5], m[6], m[7], 0, 96, 96];
        let bytes = textmetrica_bytes(longs, [0x20, 0xff, 0x80, 0x20, italic, 0, 0, 0, 0]);
        if !write_guest(win, env, out, &bytes)? {
            return Err(unsupported(API, "書けない出力先"));
        }
        return Ok(Reply::Return(1));
    }
    default_font(win, API, dc)?;
    let bytes = textmetrica_bytes(METRICS.map(i64::from), METRIC_BYTES);
    if !write_guest(win, env, out, &bytes)? {
        return Err(unsupported(API, "書けない出力先"));
    }
    Ok(Reply::Return(1))
}

/// # 契約
/// - 前: なし
/// - 拒む: NULL でも DC でもないハンドル、既定でないフォント、負の長さ、読めない文字列、制御文字 (0x00-0x1F・0x7F)、書けない出力先なら `End`
/// - 後: NULL の DC は ERROR_INVALID_HANDLEで FALSE。他は文字列の幅 (ASCII の幅の表の和。cp932 の lead byte と続くバイトの対は一律 16、0x80-0xFF の単バイトは測った表。文字の間隔が 0 でなければ文字ごとに間隔を足す) と高さ (空でなければ 18、空なら 0) を SIZE に書いて TRUE。長さは `len` の文字まで。最後のエラーは変えない @test(sake::gditext gditext::the_gditext_scenario_matches_windows)
/// - 変える: env, win
/// - 失敗: 変えうる env — 最後のエラーを書く途中で止まる
fn get_text_extent_point32_a(win: &mut Windows, env: &mut Env<'_>, at: At, [dc, text, len, out]: [u32; 4]) -> Result<Reply, End> {
    const API: &str = "GetTextExtentPoint32A";
    if dc == 0 {
        return win.fail(env, at.thread, WinError::INVALID_HANDLE, 0);
    }
    if len & 0x8000_0000 != 0 {
        return Err(unsupported(API, "負の長さ"));
    }
    if let Some((ttf, logical)) = memfont_of(win, dc) {
        let len = usize::try_from(len).unwrap_or_default();
        let mut width = 0i64;
        let extra = i64::from(dc_ref_of(win, API, dc)?.attributes.extra);
        if len > 0 {
            let bytes = read_guest(win, env, text, len)?.ok_or(unsupported(API, "読めない文字列"))?;
            for at in 0..len {
                let byte = bytes.get(at).copied().unwrap_or_default();
                if !(0x20..=0x7E).contains(&byte) {
                    return Err(unsupported(API, "ASCII 外の文字"));
                }
                let w = memfont_width(&ttf, &logical, byte).ok_or(unsupported(API, "大きさの決まらないフォント"))?;
                width = width.checked_add(memfont_extra(w, extra)).ok_or(unsupported(API, "大きすぎる幅"))?;
            }
        }
        let m = super::textfont::metrics(&ttf, &logical).ok_or(unsupported(API, "大きさの決まらないフォント"))?;
        let height = if len == 0 { 0 } else { m.first().copied().unwrap_or(0) };
        let mut size = Vec::with_capacity(8);
        size.extend_from_slice(&i32::try_from(width).unwrap_or(0).to_le_bytes());
        size.extend_from_slice(&i32::try_from(height).unwrap_or(0).to_le_bytes());
        if !write_guest(win, env, out, &size)? {
            return Err(unsupported(API, "書けない出力先"));
        }
        return Ok(Reply::Return(1));
    }
    default_font(win, API, dc)?;
    if len & 0x8000_0000 != 0 {
        return Err(unsupported(API, "負の長さ"));
    }
    let len = usize::try_from(len).unwrap_or_default();
    let mut width = 0u32;
    let mut chars = 0u32;
    if len > 0 {
        let bytes = read_guest(win, env, text, len)?.ok_or(unsupported(API, "読めない文字列"))?;
        let mut at = 0usize;
        while at < len {
            let byte = bytes.get(at).copied().unwrap_or_default();
            if is_lead(byte) && at < len.saturating_sub(1) {
                width = width.wrapping_add(DOUBLE);
                at = at.saturating_add(2);
                chars = chars.wrapping_add(1);
                continue;
            }
            width = width.wrapping_add(byte_width(byte).ok_or(unsupported(API, "制御文字"))?);
            at = at.saturating_add(1);
            chars = chars.wrapping_add(1);
        }
    }
    let extra = dc_ref_of(win, API, dc)?.attributes.extra;
    if extra != 0 {
        width = width.wrapping_add(u32::from_le_bytes(extra.to_le_bytes()).wrapping_mul(chars));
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

/// 幅の範囲を確かめて `first` から `last` までの数を返す。
///
/// # 契約
/// - 前: なし
/// - 拒む: NULL でも DC でもないハンドルは `fail`、既定でないフォント、逆の範囲、測っていない文字の番号なら `End`
/// - 後: 範囲の文字の数 (両端を含む)
/// - 変える: なし
/// - 失敗: 何も変えない
fn width_range(win: &Windows, api: &'static str, dc: u32, first: u32, last: u32) -> Result<u32, End> {
    default_font(win, api, dc)?;
    if last < first {
        return Err(unsupported(api, "逆の範囲"));
    }
    let count = last.wrapping_sub(first).wrapping_add(1);
    for code in first..=last {
        if charcode_width(code).is_none() {
            return Err(unsupported(api, "測っていない文字の番号"));
        }
    }
    Ok(count)
}

/// # 契約
/// - 前: なし
/// - 拒む: NULL でも DC でもないハンドル、既定でないフォント、逆の範囲、測っていない文字の番号、書けない出力先なら `End`
/// - 後: NULL の DC は ERROR_INVALID_HANDLE で FALSE。他は `first` から `last` までの幅を DWORD の列に書いて TRUE (1 バイトはそのバイトの幅、cp932 の対は 16)。最後のエラーは変えない @test(sake::gditext gditext::the_gditext_scenario_matches_windows)
/// - 変える: env, win
/// - 失敗: 変えうる env — 最後のエラーを書く途中で止まる
fn get_char_width32_a(win: &mut Windows, env: &mut Env<'_>, at: At, [dc, first, last, out]: [u32; 4]) -> Result<Reply, End> {
    const API: &str = "GetCharWidth32A";
    if dc == 0 {
        return win.fail(env, at.thread, WinError::INVALID_HANDLE, 0);
    }
    if let Some((ttf, logical)) = memfont_of(win, dc) {
        if first > last {
            return Ok(Reply::Return(1));
        }
        let mut bytes = Vec::new();
        for code in first..=last {
            let byte = u8::try_from(code).map_err(|_| unsupported(API, "ASCII 外の文字"))?;
            if !(0x20..=0x7E).contains(&byte) {
                return Err(unsupported(API, "ASCII 外の文字"));
            }
            let w = memfont_width(&ttf, &logical, byte).ok_or(unsupported(API, "大きさの決まらないフォント"))?;
            bytes.extend_from_slice(&i32::try_from(w).unwrap_or(0).to_le_bytes());
        }
        if !write_guest(win, env, out, &bytes)? {
            return Err(unsupported(API, "書けない出力先"));
        }
        return Ok(Reply::Return(1));
    }
    let count = width_range(win, API, dc, first, last)?;
    let mut bytes = Vec::new();
    for code in first..=last {
        bytes.extend_from_slice(&charcode_width(code).unwrap_or_default().to_le_bytes());
    }
    let expect = usize::try_from(count).unwrap_or_default().saturating_mul(4);
    if bytes.len() != expect || !write_guest(win, env, out, &bytes)? {
        return Err(unsupported(API, "書けない出力先"));
    }
    Ok(Reply::Return(1))
}

/// # 契約
/// - 前: なし
/// - 拒む: NULL でも DC でもないハンドル、既定でないフォント、逆の範囲、測っていない文字の番号、書けない出力先なら `End`
/// - 後: NULL の DC は ERROR_INVALID_HANDLE で FALSE。他は `first` から `last` までの ABC (前の隙間 0・幅・後の隙間 0) を ABC の列に書いて TRUE。最後のエラーは変えない @test(sake::gditext gditext::the_gditext_scenario_matches_windows)
/// - 変える: env, win
/// - 失敗: 変えうる env — 最後のエラーを書く途中で止まる
fn get_char_abc_widths_a(win: &mut Windows, env: &mut Env<'_>, at: At, [dc, first, last, out]: [u32; 4]) -> Result<Reply, End> {
    const API: &str = "GetCharABCWidthsA";
    if dc == 0 {
        return win.fail(env, at.thread, WinError::INVALID_HANDLE, 0);
    }
    if let Some((ttf, logical)) = memfont_of(win, dc) {
        if first > last {
            return Ok(Reply::Return(1));
        }
        let mut bytes = Vec::new();
        for code in first..=last {
            let byte = u8::try_from(code).map_err(|_| unsupported(API, "ASCII 外の文字"))?;
            if !(0x20..=0x7E).contains(&byte) {
                return Err(unsupported(API, "ASCII 外の文字"));
            }
            let (a, b, c) = super::textfont::abc(&ttf, &logical, u32::from(byte)).ok_or(unsupported(API, "アウトラインの無いグリフ"))?;
            bytes.extend_from_slice(&i32::try_from(a).unwrap_or(0).to_le_bytes());
            bytes.extend_from_slice(&i32::try_from(b).unwrap_or(0).to_le_bytes());
            bytes.extend_from_slice(&i32::try_from(c).unwrap_or(0).to_le_bytes());
        }
        if !write_guest(win, env, out, &bytes)? {
            return Err(unsupported(API, "書けない出力先"));
        }
        return Ok(Reply::Return(1));
    }
    let _count = width_range(win, API, dc, first, last)?;
    let mut bytes = Vec::new();
    for code in first..=last {
        bytes.extend_from_slice(&0u32.to_le_bytes());
        bytes.extend_from_slice(&charcode_width(code).unwrap_or_default().to_le_bytes());
        bytes.extend_from_slice(&0u32.to_le_bytes());
    }
    if !write_guest(win, env, out, &bytes)? {
        return Err(unsupported(API, "書けない出力先"));
    }
    Ok(Reply::Return(1))
}

/// # 契約
/// - 前: なし
/// - 拒む: NULL でも DC でもないハンドル、既定でないフォント、負の長さ、読めない文字列、制御文字、書けない出力先なら `End`
/// - 後: NULL の DC は ERROR_INVALID_HANDLE で FALSE。fit が NULL でなければ最大の幅に収まるバイト数を `fit` に、各バイトまでの累積の幅 (2 バイト文字は両バイトに同じ値) を収まる分だけ `partial` に。fit が NULL なら最大の幅は無視する。文字列全体の幅と高さを `size` に書いて TRUE。fit と partial は NULL でもよい。size が NULL なら FALSE。最後のエラーは変えない @test(sake::gditext gditext::the_gditext_scenario_matches_windows)
/// - 変える: env, win
/// - 失敗: 変えうる env — 最後のエラーを書く途中で止まる
fn get_text_extent_ex_point_a(win: &mut Windows, env: &mut Env<'_>, at: At, [dc, text, len, maxwidth, fit, partial, size]: [u32; 7]) -> Result<Reply, End> {
    const API: &str = "GetTextExtentExPointA";
    if dc == 0 {
        return win.fail(env, at.thread, WinError::INVALID_HANDLE, 0);
    }
    default_font(win, API, dc)?;
    if size == 0 {
        return win.fail(env, at.thread, WinError::INVALID_PARAMETER, 0);
    }
    if len & 0x8000_0000 != 0 {
        return Err(unsupported(API, "負の長さ"));
    }
    let len = usize::try_from(len).unwrap_or_default();
    // cp932 の文字を (その文字のバイト数, 幅) で持つ。ANSI 版の fit と lpDx は文字数ではなく
    // バイト単位で、2 バイト文字の各バイトにはその文字全体までの同じ累積幅が入る。lead byte に
    // 続くバイトは trail byte の範囲外でも 2 バイト目として消費する (実機プローブ)。
    let mut glyphs = Vec::new();
    if len > 0 {
        let bytes = read_guest(win, env, text, len)?.ok_or(unsupported(API, "読めない文字列"))?;
        let mut at = 0usize;
        while at < len {
            let byte = bytes.get(at).copied().unwrap_or_default();
            if is_lead(byte) && at < len.saturating_sub(1) {
                glyphs.push((2usize, DOUBLE));
                at = at.saturating_add(2);
                continue;
            }
            glyphs.push((1usize, byte_width(byte).ok_or(unsupported(API, "制御文字"))?));
            at = at.saturating_add(1);
        }
    }
    let mut cumulative_by_byte = Vec::new();
    let mut cumulative = 0u32;
    for (bytes, width) in glyphs.iter() {
        cumulative = cumulative.wrapping_add(*width);
        for _ in 0..*bytes {
            cumulative_by_byte.push(cumulative);
        }
    }
    let negative = maxwidth & 0x8000_0000 != 0;
    let fitted = if fit == 0 {
        u32::try_from(len).unwrap_or(u32::MAX)
    } else if negative {
        0
    } else {
        u32::try_from(cumulative_by_byte.iter().take_while(|v| **v <= maxwidth).count()).unwrap_or(u32::MAX)
    };
    if fit != 0 && !write_guest(win, env, fit, &fitted.to_le_bytes())? {
        return Err(unsupported(API, "書けない出力先"));
    }
    if partial != 0 {
        let count = usize::try_from(fitted).unwrap_or_default();
        let mut bytes = Vec::new();
        for value in cumulative_by_byte.iter().take(count) {
            bytes.extend_from_slice(&value.to_le_bytes());
        }
        if !write_guest(win, env, partial, &bytes)? {
            return Err(unsupported(API, "書けない出力先"));
        }
    }
    let total = cumulative_by_byte.last().copied().unwrap_or(0);
    let height = if len == 0 { 0 } else { HEIGHT };
    let mut size_bytes = Vec::with_capacity(8);
    size_bytes.extend_from_slice(&total.to_le_bytes());
    size_bytes.extend_from_slice(&height.to_le_bytes());
    if !write_guest(win, env, size, &size_bytes)? {
        return Err(unsupported(API, "書けない出力先"));
    }
    Ok(Reply::Return(1))
}

/// # 契約
/// - 前: なし
/// - 拒む: NULL でも DC でもないハンドル、既定でないフォント、0 の大きさ、書けない出力先なら `End`
/// - 後: NULL の DC は ERROR_INVALID_HANDLE で 0。他はフォントの名前 ("System") を大きさ -1 までの長さで NUL 終わりで書いて、書いた長さ (NUL は数えない) を返す。最後のエラーは変えない @test(sake::gditext gditext::the_gditext_scenario_matches_windows)
/// - 変える: env, win
/// - 失敗: 変えうる env, win — 最後のエラーを書く途中で止まる
fn get_text_face_a(win: &mut Windows, env: &mut Env<'_>, at: At, [dc, size, out]: [u32; 3]) -> Result<Reply, End> {
    const API: &str = "GetTextFaceA";
    const FACE: &[u8] = b"System";
    if dc == 0 {
        return win.fail(env, at.thread, WinError::INVALID_HANDLE, 0);
    }
    default_font(win, API, dc)?;
    if size == 0 {
        return Err(unsupported(API, "0 の大きさ"));
    }
    let room = usize::try_from(size).unwrap_or_default().saturating_sub(1);
    let shown = room.min(FACE.len());
    let mut bytes = Vec::with_capacity(shown.saturating_add(1));
    bytes.extend_from_slice(FACE.get(..shown).unwrap_or(&[]));
    bytes.push(0);
    if !write_guest(win, env, out, &bytes)? {
        return Err(unsupported(API, "書けない出力先"));
    }
    Ok(Reply::Return(u32::try_from(shown).unwrap_or_default()))
}

/// GetGlyphOutlineA: グリフのアウトライン (GGO_BITMAP ではビットマップ)。
///
/// # 契約
/// - 前: なし
/// - 拒む: GGO_BITMAP でない形式、メモリのフォントでないフォント、ASCII 外の文字、走査変換できないグリフ、書けない出力先なら `End`
/// - 後: 必要なバイト数を返す。バッファが足りればビットマップを、gm が NULL でなければ GLYPHMETRICS を書く @test(sake::gdifont gdifont::the_gdifont_scenario_matches_windows)
/// - 変える: env, win
/// - 失敗: 変えうる env, win
fn get_glyph_outline_a(win: &mut Windows, env: &mut Env<'_>, at: At, [dc, ch, format, gm, size, buf, _mat]: [u32; 7]) -> Result<Reply, End> {
    const API: &str = "GetGlyphOutlineA";
    if format != 1 {
        return Err(unsupported(API, "GGO_BITMAP でない形式"));
    }
    let Some((font, logical)) = memfont_of(win, dc) else {
        return Err(unsupported(API, "メモリのフォントでないフォント"));
    };
    if ch > 0xFF {
        return Err(unsupported(API, "ASCII 外の文字"));
    }
    let Some(outline) = super::textfont::glyph_outline(&font, &logical, ch) else {
        return Err(unsupported(API, "走査変換できないグリフ"));
    };
    let super::textfont::Outline { need, bx, by, ox, oy, inc, bits } = outline;
    let mut gmb = Vec::with_capacity(20);
    gmb.extend(u32::try_from(bx).unwrap_or(0).to_le_bytes());
    gmb.extend(u32::try_from(by).unwrap_or(0).to_le_bytes());
    gmb.extend(i32::try_from(ox).unwrap_or(0).to_le_bytes());
    gmb.extend(i32::try_from(oy).unwrap_or(0).to_le_bytes());
    gmb.extend(i16::try_from(inc).unwrap_or(0).to_le_bytes());
    gmb.extend(0i16.to_le_bytes());
    if gm != 0 && !write_guest(win, env, gm, &gmb)? {
        return Err(unsupported(API, "書けない GLYPHMETRICS"));
    }
    if buf != 0 && u64::from(size) >= u64::try_from(need).unwrap_or(0) && !bits.is_empty() && !write_guest(win, env, buf, &bits)? {
        return Err(unsupported(API, "書けないビットマップ"));
    }
    win.fail(env, at.thread, WinError::SUCCESS, u32::try_from(need).unwrap_or(0))
}
