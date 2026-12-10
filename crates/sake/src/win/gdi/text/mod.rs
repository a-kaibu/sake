//! テキストの計測 API: Win32 の引数・メモリ・エラーの層 (guest/gditext.golden)。
//!
//! グリフは描けないが、既定のフォント (SYSTEM_FONT) の大きさと文字の幅は実機で測った。
//! 幅は文字ごとの和で、ASCII は 1 文字ずつ測った表、cp932 の 2 バイト文字 (lead byte に続く対) は
//! 一律 16、0x80-0xFF の単バイト (半角カナなど) も 1 バイトずつ測った表。高さは空でなければ
//! tmHeight の 18 (空なら 0)。制御文字 (0x00-0x1F・0x7F) と既定でないフォントは測っていないので拒む。

use super::api::{dc_ref_of, read_guest, write_guest};
use super::Hgdi;

mod abi;
mod encoding;
mod metrics;

pub(crate) use metrics::memfont_extra;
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

/// メモリフォントの計測を止めた理由を API の拒否にする。
///
/// # 契約
/// - 前: なし
/// - 後: 計測を止めた理由に対応する `End`
/// - 変える: なし
/// - 失敗: 何も変えない
fn memfont_error(api: &'static str, error: metrics::MemfontError) -> End {
    match error {
        metrics::MemfontError::NonAscii => unsupported(api, "ASCII 外の文字"),
        metrics::MemfontError::Unsized => unsupported(api, "大きさの決まらないフォント"),
        metrics::MemfontError::Overflow => unsupported(api, "大きすぎる幅"),
        metrics::MemfontError::NoOutline => unsupported(api, "アウトラインの無いグリフ"),
    }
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
        let bytes = abi::textmetrica_bytes(longs, [0x20, 0xff, 0x80, 0x20, italic, 0, 0, 0, 0]);
        if !write_guest(win, env, out, &bytes)? {
            return Err(unsupported(API, "書けない出力先"));
        }
        return Ok(Reply::Return(1));
    }
    default_font(win, API, dc)?;
    let bytes = abi::textmetrica_bytes(metrics::METRICS.map(i64::from), metrics::METRIC_BYTES);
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
        let extra = i64::from(dc_ref_of(win, API, dc)?.attributes.extra);
        let width = if len > 0 {
            let bytes = read_guest(win, env, text, len)?.ok_or(unsupported(API, "読めない文字列"))?;
            metrics::measure_memfont(&ttf, &logical, &bytes, extra).map_err(|error| memfont_error(API, error))?.width
        } else {
            0
        };
        let m = super::textfont::metrics(&ttf, &logical).ok_or(unsupported(API, "大きさの決まらないフォント"))?;
        let height = if len == 0 { 0 } else { m.first().copied().unwrap_or(0) };
        let size = abi::size_bytes(i32::try_from(width).unwrap_or(0), i32::try_from(height).unwrap_or(0));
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
    let (mut width, chars) = if len > 0 {
        let bytes = read_guest(win, env, text, len)?.ok_or(unsupported(API, "読めない文字列"))?;
        let measured = metrics::measure_system(&bytes, false).ok_or(unsupported(API, "制御文字"))?;
        (measured.width, measured.chars)
    } else {
        (0, 0)
    };
    let extra = dc_ref_of(win, API, dc)?.attributes.extra;
    if extra != 0 {
        width = width.wrapping_add(u32::from_le_bytes(extra.to_le_bytes()).wrapping_mul(chars));
    }
    let height = if len == 0 { 0 } else { metrics::HEIGHT };
    let size = abi::size_bytes(width.cast_signed(), height.cast_signed());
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
        if metrics::charcode_width(code).is_none() {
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
        let sjis = logical.header.get(5).copied().unwrap_or(0).to_le_bytes()[3] == 0x80;
        if last > if sjis { 0xffff } else { 0xff } {
            return Ok(Reply::Return(0));
        }
        let widths = metrics::memfont_width_range(&ttf, &logical, first, last).map_err(|error| memfont_error(API, error))?;
        let mut bytes = Vec::new();
        for w in widths {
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
        bytes.extend_from_slice(&metrics::charcode_width(code).unwrap_or_default().to_le_bytes());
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
        let widths = metrics::memfont_abc_range(&ttf, &logical, first, last).map_err(|error| memfont_error(API, error))?;
        let mut bytes = Vec::new();
        for (a, b, c) in widths {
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
        bytes.extend_from_slice(&metrics::charcode_width(code).unwrap_or_default().to_le_bytes());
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
    let memfont = memfont_of(win, dc);
    if memfont.is_none() {
        default_font(win, API, dc)?;
    }
    if size == 0 {
        return win.fail(env, at.thread, WinError::INVALID_PARAMETER, 0);
    }
    if len & 0x8000_0000 != 0 {
        return Err(unsupported(API, "負の長さ"));
    }
    let len = usize::try_from(len).unwrap_or_default();
    if let Some((ttf, logical)) = memfont {
        let extra = i64::from(dc_ref_of(win, API, dc)?.attributes.extra);
        let measured = if len > 0 {
            let bytes = read_guest(win, env, text, len)?.ok_or(unsupported(API, "読めない文字列"))?;
            metrics::measure_memfont(&ttf, &logical, &bytes, extra).map_err(|error| memfont_error(API, error))?
        } else {
            metrics::MemfontMeasure { width: 0, cumulative_by_byte: Vec::new() }
        };
        let negative = maxwidth & 0x8000_0000 != 0;
        let fitted = if fit == 0 {
            u32::try_from(len).unwrap_or(u32::MAX)
        } else if negative {
            0
        } else {
            let maxwidth = i64::from(maxwidth.cast_signed());
            u32::try_from(measured.cumulative_by_byte.iter().take_while(|v| **v <= maxwidth).count()).unwrap_or(u32::MAX)
        };
        if fit != 0 && !write_guest(win, env, fit, &fitted.to_le_bytes())? {
            return Err(unsupported(API, "書けない出力先"));
        }
        if partial != 0 {
            let count = usize::try_from(fitted).unwrap_or_default();
            let mut bytes = Vec::new();
            for value in measured.cumulative_by_byte.iter().take(count) {
                bytes.extend_from_slice(&i32::try_from(*value).unwrap_or(0).to_le_bytes());
            }
            if !write_guest(win, env, partial, &bytes)? {
                return Err(unsupported(API, "書けない出力先"));
            }
        }
        let m = super::textfont::metrics(&ttf, &logical).ok_or(unsupported(API, "大きさの決まらないフォント"))?;
        let height = if len == 0 { 0 } else { m.first().copied().unwrap_or(0) };
        let size_bytes = abi::size_bytes(i32::try_from(measured.width).unwrap_or(0), i32::try_from(height).unwrap_or(0));
        if !write_guest(win, env, size, &size_bytes)? {
            return Err(unsupported(API, "書けない出力先"));
        }
        return Ok(Reply::Return(1));
    }
    // ANSI 版の fit と lpDx は文字数ではなくバイト単位で、2 バイト文字の各バイトにはその文字全体までの
    // 同じ累積幅が入る。lead byte に続くバイトは trail byte の範囲外でも 2 バイト目として消費する (実機プローブ)。
    let cumulative_by_byte = if len > 0 {
        let bytes = read_guest(win, env, text, len)?.ok_or(unsupported(API, "読めない文字列"))?;
        metrics::measure_system(&bytes, true).ok_or(unsupported(API, "制御文字"))?.cumulative_by_byte
    } else {
        Vec::new()
    };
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
    let height = if len == 0 { 0 } else { metrics::HEIGHT };
    let size_bytes = abi::size_bytes(total.cast_signed(), height.cast_signed());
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
    let gmb = abi::glyphmetrics_bytes(bx, by, ox, oy, inc);
    if gm != 0 && !write_guest(win, env, gm, &gmb)? {
        return Err(unsupported(API, "書けない GLYPHMETRICS"));
    }
    if buf != 0 && u64::from(size) >= u64::try_from(need).unwrap_or(0) && !bits.is_empty() && !write_guest(win, env, buf, &bits)? {
        return Err(unsupported(API, "書けないビットマップ"));
    }
    win.fail(env, at.thread, WinError::SUCCESS, u32::try_from(need).unwrap_or(0))
}
