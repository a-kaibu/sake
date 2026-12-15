//! テキストの計測 API: Win32 の引数・メモリ・エラーの層 (guest/gditext.golden)。
//!
//! グリフは描けないが、既定のフォント (SYSTEM_FONT) の大きさと文字の幅は実機で測った。
//! 幅は文字ごとの和で、ASCII は 1 文字ずつ測った表、cp932 の 2 バイト文字 (lead byte に続く対) は
//! 一律 16、0x80-0xFF の単バイト (半角カナなど) も 1 バイトずつ測った表。高さは空でなければ
//! tmHeight の 18 (空なら 0)。制御文字 (0x00-0x1F・0x7F) と既定でないフォントは測っていないので拒む。

use super::api::{dc_ref_of, read_guest, write_guest};
use super::Hgdi;

mod abi;
pub(crate) mod encoding;
mod metrics;

pub(crate) use metrics::memfont_extra;
use crate::end::End;
use crate::win::api::{Api, At, api, unsupported};
use crate::win::api::{read_vec, write_guest as write_guest_raising};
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
/// DC に選んだフォントがメモリのフォントなら、(読んだフォントと論理フォント) の参照。
///
/// # 契約
/// - 前: なし
/// - 拒む: なし
/// - 後: メモリのフォントに対応づいていれば参照、なければ `None` @test(sake::gdifont gdifont::the_gdifont_scenario_matches_windows)
pub(super) fn memfont_of(win: &Windows, dc: u32) -> Option<(&super::ttf::Ttf, &super::font::Font)> {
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
    Some((ttf, logical))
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
    // 実機は DC でないハンドルをエラーを変えずに 0 とする (membad プローブの tm.brush)。
    if win.gdi.dc_ref(Hgdi(dc)).is_none() {
        return Ok(Reply::Return(0));
    }
    if let Some((ttf, logical)) = memfont_of(win, dc) {
        let m = super::textfont::metrics(ttf, logical).ok_or(unsupported(API, "大きさの決まらないフォント"))?;
        let italic = u8::try_from(m[8]).unwrap_or(0);
        let longs = [m[0], m[1], m[2], m[3], m[4], m[5], m[6], m[7], 0, 96, 96];
        let bytes = abi::textmetrica_bytes(longs, [0x20, 0xff, 0x80, 0x20, italic, 0, 0, 0, 0]);
        // 実機は NULL の出力先は 0 を返し、書けない出力先は違反を起こす (membad プローブの tm.out_ro)。
        if out == 0 {
            return Ok(Reply::Return(0));
        }
        if let Err(reply) = write_guest_raising(win, env, at, out, &bytes)? {
            return Ok(reply);
        }
        return Ok(Reply::Return(1));
    }
    default_font(win, API, dc)?;
    let bytes = abi::textmetrica_bytes(metrics::METRICS.map(i64::from), metrics::METRIC_BYTES);
    // 実機は書けない出力先を (NULL でも) 違反を起こす — 検証しない (membad プローブの tm.out_null/out_ro)。
    if let Err(reply) = write_guest_raising(win, env, at, out, &bytes)? {
        return Ok(reply);
    }
    Ok(Reply::Return(1))
}

/// # 契約
/// - 前: なし
/// - 拒む: 既定でないフォント、読めない文字列、制御文字 (0x00-0x1F・0x7F) なら `End`
/// - 後: NULL の DC は ERROR_INVALID_HANDLE、DC でないハンドルと負の長さは ERROR_INVALID_PARAMETER で FALSE。他は文字列の幅 (ASCII の幅の表の和。cp932 の lead byte と続くバイトの対は一律 16、0x80-0xFF の単バイトは測った表。文字の間隔が 0 でなければ文字ごとに間隔を足す) と高さ (空でなければ 18、空なら 0) を SIZE に書いて TRUE。長さは `len` の文字まで。正の長さでは最後のエラーを 0 にし、長さ 0 では変えない @test(sake::gditext gditext::the_gditext_scenario_matches_windows)
/// - 変える: env, win
/// - 失敗: 変えうる env — 最後のエラーを書く途中で止まる
fn get_text_extent_point32_a(win: &mut Windows, env: &mut Env<'_>, at: At, [dc, text, len, out]: [u32; 4]) -> Result<Reply, End> {
    const API: &str = "GetTextExtentPoint32A";
    if dc == 0 {
        return win.fail(env, at.thread, WinError::INVALID_HANDLE, 0);
    }
    // 実機は DC でないハンドルを ERROR_INVALID_PARAMETER で 0 とする (membad プローブの tep32.brush)。
    if win.gdi.dc_ref(Hgdi(dc)).is_none() {
        return win.fail(env, at.thread, WinError::INVALID_PARAMETER, 0);
    }
    // 実機は負の長さを ERROR_INVALID_PARAMETER で 0 とする (membad プローブの tep.neglen)。
    if len & 0x8000_0000 != 0 {
        return win.fail(env, at.thread, WinError::INVALID_PARAMETER, 0);
    }
    // 実機は正の長さでは (成功でも出力の検証に落ちても) 最後のエラーを 0 にするが、
    // 長さ 0 の仕事の無い道ではエラーを変えない (membad プローブの tep.control/len0/out_null/out_ro)。
    if len != 0 {
        win.set_last_error(env, at.thread, WinError(0))?;
    }
    // 実機は文字列を末尾のバイトから読む (membad プローブの tepin.len1-8 — 違反の番地は
    // どの長さでも len−1)。先に末尾のバイトへ触れて違反の場所を揃える。
    if len != 0 {
        if let Err(reply) = crate::win::api::read_bytes::<1>(win, env, at, text.wrapping_add(len.wrapping_sub(1)))? {
            return Ok(reply);
        }
    }
    if let Some((ttf, logical)) = memfont_of(win, dc) {
        let len = usize::try_from(len).unwrap_or_default();
        let extra = i64::from(dc_ref_of(win, API, dc)?.attributes.extra);
        let width = if len > 0 {
            let bytes = match read_vec(win, env, at, text, len)? {
                Ok(bytes) => bytes,
                Err(reply) => return Ok(reply),
            };
            metrics::measure_memfont(ttf, logical, &bytes, extra, false).map_err(|error| memfont_error(API, error))?.width
        } else {
            0
        };
        let m = super::textfont::metrics(ttf, logical).ok_or(unsupported(API, "大きさの決まらないフォント"))?;
        let height = if len == 0 { 0 } else { m.first().copied().unwrap_or(0) };
        let size = abi::size_bytes(i32::try_from(width).unwrap_or(0), i32::try_from(height).unwrap_or(0));
        // 実機は出力先が書けなくても (NULL・読み取り専用のどちらでも) 違反を起こさず 0 を返す (membad プローブの tep.out_null/out_ro)。
        if !write_guest(win, env, out, &size)? {
            return Ok(Reply::Return(0));
        }
        return Ok(Reply::Return(1));
    }
    default_font(win, API, dc)?;
    let len = usize::try_from(len).unwrap_or_default();
    let (mut width, chars) = if len > 0 {
        let bytes = match read_vec(win, env, at, text, len)? {
            Ok(bytes) => bytes,
            Err(reply) => return Ok(reply),
        };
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
    // 実機は出力先が書けなくても違反を起こさず 0 を返す (membad プローブの tep.out_null/out_ro)。
    if !write_guest(win, env, out, &size)? {
        return Ok(Reply::Return(0));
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


/// 幅の列を出力先に書く。実機は NULL の出力先は ERROR_INVALID_PARAMETER で FALSE、
/// 他の書けない出力先は違反を起こす (membad プローブの gcw.out_null/out_ro)。
///
/// # 契約
/// - 前: なし
/// - 拒む: kome の失敗なら `End`
/// - 後: 書ければ TRUE、NULL なら ERROR_INVALID_PARAMETER で FALSE、他の書けない出力先なら access violation の答え
/// - 変える: env, win
/// - 失敗: 変えうる env, win — 最後のエラーを書く途中で止まる
fn write_widths(win: &mut Windows, env: &mut Env<'_>, at: At, out: u32, bytes: &[u8]) -> Result<Reply, End> {
    if out == 0 {
        return win.fail(env, at.thread, WinError::INVALID_PARAMETER, 0);
    }
    if let Err(reply) = write_guest_raising(win, env, at, out, bytes)? {
        return Ok(reply);
    }
    Ok(Reply::Return(1))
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
    // 実機は DC でないハンドルを ERROR_INVALID_PARAMETER で 0 とする (membad プローブの gcw32.brush)。
    if win.gdi.dc_ref(Hgdi(dc)).is_none() {
        return win.fail(env, at.thread, WinError::INVALID_PARAMETER, 0);
    }
    if let Some((ttf, logical)) = memfont_of(win, dc) {
        if first > last {
            return Ok(Reply::Return(1));
        }
        let max_code = if logical.is_shiftjis() { 0xffff } else { 0xff };
        if last > max_code {
            return Ok(Reply::Return(0));
        }
        let widths = metrics::memfont_width_range(ttf, logical, first, last).map_err(|error| memfont_error(API, error))?;
        let mut bytes = Vec::new();
        for w in widths {
            bytes.extend_from_slice(&i32::try_from(w).unwrap_or(0).to_le_bytes());
        }
        return write_widths(win, env, at, out, &bytes);
    }
    let _count = width_range(win, API, dc, first, last)?;
    let mut bytes = Vec::new();
    for code in first..=last {
        bytes.extend_from_slice(&metrics::charcode_width(code).unwrap_or_default().to_le_bytes());
    }
    write_widths(win, env, at, out, &bytes)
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
    // 実機は DC でないハンドルを ERROR_INVALID_HANDLE で 0 とする (membad プローブの abcw.brush)。
    if win.gdi.dc_ref(Hgdi(dc)).is_none() {
        return win.fail(env, at.thread, WinError::INVALID_HANDLE, 0);
    }
    if let Some((ttf, logical)) = memfont_of(win, dc) {
        if first > last {
            return Ok(Reply::Return(1));
        }
        let widths = metrics::memfont_abc_range(ttf, logical, first, last).map_err(|error| memfont_error(API, error))?;
        let mut bytes = Vec::new();
        for (a, b, c) in widths {
            bytes.extend_from_slice(&i32::try_from(a).unwrap_or(0).to_le_bytes());
            bytes.extend_from_slice(&i32::try_from(b).unwrap_or(0).to_le_bytes());
            bytes.extend_from_slice(&i32::try_from(c).unwrap_or(0).to_le_bytes());
        }
        return write_widths(win, env, at, out, &bytes);
    }
    let _count = width_range(win, API, dc, first, last)?;
    let mut bytes = Vec::new();
    for code in first..=last {
        bytes.extend_from_slice(&0u32.to_le_bytes());
        bytes.extend_from_slice(&metrics::charcode_width(code).unwrap_or_default().to_le_bytes());
        bytes.extend_from_slice(&0u32.to_le_bytes());
    }
    write_widths(win, env, at, out, &bytes)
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
    // 実機は DC でないハンドルを ERROR_INVALID_HANDLE で 0 とする (membad プローブの tepex.brush)。
    if win.gdi.dc_ref(Hgdi(dc)).is_none() {
        return win.fail(env, at.thread, WinError::INVALID_HANDLE, 0);
    }
    let memfont = memfont_of(win, dc);
    if memfont.is_none() {
        default_font(win, API, dc)?;
    }
    // 実機は NULL の size をエラーを変えずに 0 で返す (membad プローブの tepex.size_null)。
    if size == 0 {
        return Ok(Reply::Return(0));
    }
    // 実機は負の長さを graceful に 0 とする (membad プローブの tep.neglen)。
    if len & 0x8000_0000 != 0 {
        return Ok(Reply::Return(0));
    }
    let len = usize::try_from(len).unwrap_or_default();
    // 実機は NULL の文字列をエラーで返す (membad プローブの tepex.in_null)。
    if len != 0 && text == 0 {
        return win.fail(env, at.thread, WinError::INVALID_PARAMETER, 0);
    }
    let bytes = if len == 0 { Vec::new() } else {
        read_guest(win, env, text, len)?.ok_or(unsupported(API, "読めない文字列"))?
    };
    let cumulative = fit != 0 || partial != 0;
    let (total, height, widths) = if let Some((ttf, logical)) = memfont {
        let extra = i64::from(dc_ref_of(win, API, dc)?.attributes.extra);
        let measured = metrics::measure_memfont(ttf, logical, &bytes, extra, cumulative).map_err(|error| memfont_error(API, error))?;
        let m = super::textfont::metrics(ttf, logical).ok_or(unsupported(API, "大きさの決まらないフォント"))?;
        (measured.width, m.first().copied().unwrap_or(0), measured.cumulative_by_byte)
    } else {
        let measured = metrics::measure_system(&bytes, cumulative).ok_or(unsupported(API, "制御文字"))?;
        (i64::from(measured.width.cast_signed()), i64::from(metrics::HEIGHT), measured.cumulative_by_byte)
    };
    let fitted = if fit == 0 {
        u32::try_from(len).unwrap_or(u32::MAX)
    } else if maxwidth.cast_signed() < 0 {
        0
    } else {
        u32::try_from(widths.iter().take_while(|v| **v <= i64::from(maxwidth)).count()).unwrap_or(u32::MAX)
    };
    // 実機は fit と size の書けない出力先を 0 で返し、partial の書けない出力先は access violation (membad プローブの tepex.fit_ro/size_ro/partial_ro)。エラーは書き込みの前に消える。
    win.set_last_error(env, at.thread, WinError::SUCCESS)?;
    if fit != 0 && !write_guest(win, env, fit, &fitted.to_le_bytes())? {
        return Ok(Reply::Return(0));
    }
    if partial != 0 {
        let count = usize::try_from(fitted).unwrap_or_default();
        let mut bytes = Vec::new();
        for value in widths.iter().take(count) {
            bytes.extend_from_slice(&i32::try_from(*value).unwrap_or(0).to_le_bytes());
        }
        if let Err(reply) = write_guest_raising(win, env, at, partial, &bytes)? {
            return Ok(reply);
        }
    }
    let height = if len == 0 { 0 } else { i32::try_from(height).unwrap_or(0) };
    let size_bytes = abi::size_bytes(i32::try_from(total).unwrap_or(0), height);
    if !write_guest(win, env, size, &size_bytes)? {
        return Ok(Reply::Return(0));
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
    // 実機は DC でないハンドルをエラーを変えずに 0 とする (membad プローブの textface.brush)。
    if win.gdi.dc_ref(Hgdi(dc)).is_none() {
        return Ok(Reply::Return(0));
    }
    default_font(win, API, dc)?;
    // 実機は 0 の大きさを ERROR_INVALID_PARAMETER で 0 とする (membad プローブの textface.size0)。
    if size == 0 {
        return win.fail(env, at.thread, crate::win::WinError::INVALID_PARAMETER, 0);
    }
    // 実機は NULL の出力を大きさの問い合わせとして要る長さ (終わりの 0 を含む) を返し、
    // 書けない野性は検証せず access violation (membad プローブの textface.*)。
    if out == 0 {
        return Ok(Reply::Return(u32::try_from(FACE.len()).unwrap_or_default() + 1));
    }
    let room = usize::try_from(size).unwrap_or_default().saturating_sub(1);
    let shown = room.min(FACE.len());
    let mut bytes = Vec::with_capacity(shown.saturating_add(1));
    bytes.extend_from_slice(FACE.get(..shown).unwrap_or(&[]));
    bytes.push(0);
    if let Err(reply) = write_guest_raising(win, env, at, out, &bytes)? {
        return Ok(reply);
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
    // SHIFTJIS_CHARSET では ch は cp932 の番号 (0x82a0 のような対)。Unicode に直す。
    // 正しくない番号は測っていないので glyph 0 (u32::MAX は cmap に無い) にする。
    let cp = if logical.is_shiftjis() {
        use crate::win::codepage::cp932::{self, Invalid};
        if ch > 0xFFFF {
            return Err(unsupported(API, "ASCII 外の文字"));
        }
        // 単バイト (半角カナの 0xa1-0xdf を含む) も cp932 として Unicode に直す。
        let bytes = if ch < 0x100 {
            vec![u8::try_from(ch).unwrap_or(0)]
        } else {
            let [lo, hi, ..] = ch.to_le_bytes();
            if encoding::is_lead(hi) && encoding::is_trail(lo) {
                vec![hi, lo]
            } else {
                Vec::new()
            }
        };
        let decoded = (!bytes.is_empty()).then(|| cp932::decode(&bytes, Invalid::Fail));
        match decoded {
            Some(Ok(units)) if !units.is_empty() => u32::from(units.first().copied().unwrap_or(0)),
            _ => u32::MAX,
        }
    } else {
        if ch > 0xFF {
            return Err(unsupported(API, "ASCII 外の文字"));
        }
        ch
    };
    let Some(outline) = super::textfont::glyph_outline(font, logical, cp) else {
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
