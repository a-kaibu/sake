//! テキストの計測 API: Win32 の引数・メモリ・エラーの層 (guest/gditext.golden)。
//!
//! グリフは描けないが、既定のフォント (SYSTEM_FONT) の大きさと文字の幅は実機で測った。
//! 幅は文字ごとの和で、ASCII は 1 文字ずつ測った表、cp932 の 2 バイト文字 (lead byte に続く対) は
//! 一律 16、0x80-0xFF の単バイト (半角カナなど) も 1 バイトずつ測った表。高さは空でなければ
//! tmHeight の 18 (空なら 0)。制御文字 (0x00-0x1F・0x7F) と既定でないフォントは測っていないので拒む。

pub mod font;
pub mod fontlist;
pub mod fontfile;
pub(crate) mod outlinetm;
pub(crate) mod draw;
pub(crate) mod truetype;
pub mod ttf;
mod strike;
mod substitute;
pub mod sysface;
pub mod system;
mod cleartype;
pub(crate) mod outline;
mod bytecode;
pub(crate) mod glyphform;
pub(in crate::win) mod letter;

use crate::win::cases::Gdi32Case;
use crate::guest::Va;
use crate::win::ctx::Ctx;
use crate::win::gdi32::Gdi;
use crate::win::abi::{self, Guest};
use super::api::dc_ref_of;
use super::Hgdi;
use crate::win::kernel32::codepage::drawn_japanese;

mod wire;
mod encoding;
pub(in crate::win) mod measured;
mod metrics;

use self::measured::{get_font_language_info, measured_of};
pub(crate) use self::metrics::memfont_extra;
use crate::end::End;
use crate::win::api::{Api, api, unsupported};
use crate::win::error::WinError;
use crate::win::Reply;

/// テキストの計測の関数。
pub static APIS: [Api; 10] = [
    api!(Gdi32, "GetTextMetricsA", get_text_metrics_a),
    api!(Gdi32, "GetTextMetricsW", get_text_metrics_w),
    api!(Gdi32, "GetTextExtentPoint32A", get_text_extent_point32_a),
    api!(Gdi32, "GetTextExtentPoint32W", get_text_extent_point32_w),
    api!(Gdi32, "GetCharWidth32A", get_char_width32_a),
    api!(Gdi32, "GetCharABCWidthsA", get_char_abc_widths_a),
    api!(Gdi32, "GetTextExtentExPointA", get_text_extent_ex_point_a),
    api!(Gdi32, "GetTextFaceA", get_text_face_a),
    api!(Gdi32, "GetGlyphOutlineA", get_glyph_outline_a),
    api!(Gdi32, "GetFontLanguageInfo", get_font_language_info),
];

/// SYSTEM_FONT の番号。
const SYSTEM_FONT: u32 = 13;
/// 既定のフォントの文字の高さ (tmHeight)。
pub(in crate::win) const DEFAULT_HEIGHT: i32 = metrics::HEIGHT.cast_signed();

/// NULL の DC なら、最後のエラーを ERROR_INVALID_HANDLE にした FALSE の答え。
///
/// # 契約
/// - 拒む: 最後のエラーを書けなければ `End`
/// - 後: `dc` が 0 なら FALSE の答え (最後のエラーは ERROR_INVALID_HANDLE)、他は `None` @test(sake::guests gditext::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 最後のエラーを書く途中で止まる
///
/// 篩型で絞らない: 番地や語はどの値でも (ゲストのメモリを読み書きするだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdi>, u32) -> Result<Option<Reply>, End>)]
fn refuse_null_dc(ctx: &mut Ctx<'_, '_, Gdi>, dc: u32) -> Result<Option<Reply>, End> {
    if dc == 0 {
        return ctx.fail(WinError::INVALID_HANDLE, 0).map(Some);
    }
    Ok(None)
}

/// DC に選んだフォントがメモリのフォントなら、(読んだフォントと論理フォント) の参照。
///
/// # 契約
/// - 拒む: なし
/// - 後: メモリのフォントに対応づいていれば参照、なければ (NULL の DC も) `None` @test(sake::guests gdifont::the_default_host_matches_windows)
///
/// 篩型で絞らない: 番号や語はどの値でも (表を引くか写すだけ)
#[flux_rs::spec(fn(&Gdi, u32) -> Option<(&super::text::ttf::Ttf, &super::text::font::Font)>)]
pub(super) fn memfont_of(gdi: &Gdi, dc: u32) -> Option<(&super::text::ttf::Ttf, &super::text::font::Font)> {
    if dc == 0 {
        return None;
    }
    let state = gdi.dc_ref(Hgdi(dc))?;
    let object = gdi.get(state.font)?;
    let super::Object::Font(logical, super::Life::Live) = object else {
        return None;
    };
    let ttf = gdi.registered(logical.bound_memfont_id()?)?;
    Some((ttf, logical))
}

/// DC に選んだフォントが機械のフォントの面に結ぶなら、(面と論理フォント)。
///
/// # 契約
/// - 拒む: なし
/// - 後: 機械のフォントの面に結ぶ生きたフォントなら面と論理フォント、なければ (NULL の DC も) `None` @test(sake::guests sysfont::the_default_host_matches_windows)
///
/// 篩型で絞らない: 番号や語はどの値でも (表を引くか写すだけ)
#[flux_rs::spec(fn(&Gdi, u32) -> Option<(system::SystemFace, &font::Font)>)]
pub(super) fn sysfont_of(gdi: &Gdi, dc: u32) -> Option<(system::SystemFace, &font::Font)> {
    if dc == 0 {
        return None;
    }
    let state = gdi.dc_ref(Hgdi(dc))?;
    let super::Object::Font(logical, super::Life::Live) = gdi.get(state.font)? else {
        return None;
    };
    match logical.bound {
        font::Bound::System(face) => Some((face, logical)),
        font::Bound::Nothing | font::Bound::Memory(_) => None,
    }
}

/// 機械のフォントの寸法を引けない理由を API の拒否にする。
///
/// # 契約
/// - 後: 面が無いなら内部の不変条件の違反、大きさが決まらないなら FontSizeUndetermined、文字が無いなら UnmeasuredCharacter、
///   描けない輪郭なら GlyphNotScanConvertible、他は UnmeasuredSystemFont @test(sake::guests sysfont::the_default_host_matches_windows)
/// - 変える: なし
/// - 失敗: 何も変えない
pub(super) fn system_error(api: &'static str, error: system::SystemError) -> End {
    match error {
        system::SystemError::NoFace => crate::win::state("機械のフォントの面が無い"),
        system::SystemError::Unsized => unsupported(api, Gdi32Case::FontSizeUndetermined),
        system::SystemError::MissingGlyph => unsupported(api, Gdi32Case::UnmeasuredCharacter),
        system::SystemError::Undrawable => unsupported(api, Gdi32Case::GlyphNotScanConvertible),
        system::SystemError::Strike(strike::StrikeError::NoStrike) => unsupported(api, Gdi32Case::GlyphWithoutStrike),
        system::SystemError::Strike(strike::StrikeError::NoGlyph) => unsupported(api, Gdi32Case::MissingStrikeGlyph),
        system::SystemError::Strike(strike::StrikeError::Unreadable) => unsupported(api, Gdi32Case::UnreadableStrike),
        system::SystemError::Linked => unsupported(api, Gdi32Case::LinkedFontGlyph),
        system::SystemError::Styled | system::SystemError::Unmeasured => unsupported(api, Gdi32Case::UnmeasuredSystemFont),
    }
}

/// 機械のフォントで文字のバイト `byte` の送り幅 (ASCII の印字できる文字 0x20-0x7E だけ測った)。
///
/// # 契約
/// - 拒む: 制御文字 (0x00-0x1F・0x7F) は ControlCharacter、0x80 以上は NonAsciiCharacter、[`system::advance`] の拒むもの
/// - 後: その文字の送り幅 (Windows 実機 guest/sysfont.golden の widths・letters) @test(sake::guests sysfont::the_default_host_matches_windows)
/// - 変える: なし
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: 文字の番号はどの値でも (範囲で分けるだけ)
#[flux_rs::spec(fn(&Gdi, &str, system::SystemFace, &font::Font, u32) -> Result<i32, End>)]
fn system_advance(gdi: &Gdi, api: &'static str, face: system::SystemFace, logical: &font::Font, code: u32) -> Result<i32, End> {
    match code {
        0x20..=0x7E => system::advance(&gdi.system, face, logical, code).map_err(|error| system_error(api, error)),
        0x00..=0x1F | 0x7F => Err(unsupported(api, Gdi32Case::ControlCharacter)),
        _ => Err(unsupported(api, Gdi32Case::NonAsciiCharacter)),
    }
}

/// 機械のフォントで測るか描く文字列 `text` の符号位置。
///
/// # 契約
/// - 拒む: 制御文字 (0x00-0x1F・0x7F) は ControlCharacter、[`system::charset`] が SHIFTJIS_CHARSET でない文字集合の 0x80 以上は NonAsciiCharacter
/// - 後: [`system::charset`] が SHIFTJIS_CHARSET なら 932 のバイトの文字 (文字の無い組は U+30FB)、他は ASCII の文字 @test(sake::guests textsys::the_default_host_matches_windows) @test(sake::guests textstrike::the_default_host_matches_windows)
/// - 変える: なし
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: 切れ端はどの長さでも (読むだけ)
#[flux_rs::spec(fn(&str, system::SystemFace, &font::Font, &[u8]) -> Result<Vec<u32>, End>)]
fn system_codes(api: &'static str, face: system::SystemFace, logical: &font::Font, text: &[u8]) -> Result<Vec<u32>, End> {
    if text.iter().any(u8::is_ascii_control) {
        return Err(unsupported(api, Gdi32Case::ControlCharacter));
    }
    if system::charset(logical.charset(), face.code_page) == Some(system::SHIFTJIS_CHARSET) {
        let units = drawn_japanese(text).ok_or(crate::win::state("置き換える 932 の変換が失敗した"))?;
        return Ok(units.into_iter().map(u32::from).collect());
    }
    if text.is_ascii() { Ok(text.iter().copied().map(u32::from).collect()) } else { Err(unsupported(api, Gdi32Case::NonAsciiCharacter)) }
}

/// 既定のフォントが選ばれているか。
///
/// # 契約
/// - 前: `dc` は DC のハンドル
/// - 拒む: 既定のフォントでなければ `Unsupported`
/// - 後: なし
/// - 変える: なし
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: 番地や語はどの値でも (ゲストのメモリを読み書きするだけ)
#[flux_rs::spec(fn(&Gdi, &str, u32) -> Result<(), End>)]
fn default_font(gdi: &Gdi, api: &'static str, dc: u32) -> Result<(), End> {
    let state = dc_ref_of(gdi, api, dc)?;
    let stock = gdi.stock(SYSTEM_FONT).ok_or(crate::win::state("標準の SYSTEM_FONT"))?;
    if state.font != stock {
        return Err(unsupported(api, Gdi32Case::NonDefaultFont));
    }
    Ok(())
}

/// メモリフォントの計測を止めた理由を API の拒否にする。
///
/// # 契約
/// - 後: 計測を止めた理由に対応する `End`
/// - 変える: なし
/// - 失敗: 何も変えない
fn memfont_error(api: &'static str, error: metrics::MemfontError) -> End {
    match error {
        metrics::MemfontError::NonAscii => unsupported(api, Gdi32Case::NonAsciiCharacter),
        metrics::MemfontError::Unsized => unsupported(api, Gdi32Case::FontSizeUndetermined),
        metrics::MemfontError::Overflow => unsupported(api, Gdi32Case::TooWide),
        metrics::MemfontError::NoOutline => unsupported(api, Gdi32Case::GlyphWithoutOutline),
    }
}

/// 出力先に `bytes` を書いて TRUE を返す。
///
/// # 契約
/// - 拒む: 書けない出力先なら `End`
/// - 後: `out` に `bytes` を書いて TRUE @test(sake::guests gditext::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: 番地や語はどの値でも (ゲストのメモリを読み書きするだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdi>, &str, u32, &[u8]) -> Result<Reply, End>)]
fn written_true(ctx: &mut Ctx<'_, '_, Gdi>, api: &'static str, out: u32, bytes: &[u8]) -> Result<Reply, End> {
    abi::write_bytes(ctx.core().process, ctx.env(), Va::new(out), bytes).or_unsupported(api, Gdi32Case::UnwritableOut)?;
    Ok(Reply::Return(1))
}

/// # 契約
/// - 拒む: NULL でも DC でもないハンドル、既定でもメモリのフォントでも機械のフォントでもないフォント、機械のフォントの [`system::metrics`] と [`system::chars`] の拒むもの、書けない出力先なら `End`
/// - 後: NULL の DC は ERROR_INVALID_HANDLE で FALSE。他は TEXTMETRICA の 53 バイトを書いて TRUE: 11 個の LONG と 9 個の BYTE (機械のフォントは [`system::metrics`] の寸法、行間・overhang・斜体・下線・打ち消し線は 0、縦横比は 96)。構造体の末尾の padding (3 バイト) は書かない。最後のエラーは変えない @test(sake::guests gditext::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 最後のエラーを書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdi>, (u32, u32)) -> Result<Reply, End>)]
fn get_text_metrics_a(ctx: &mut Ctx<'_, '_, Gdi>, (dc, out): (u32, u32)) -> Result<Reply, End> {
    const API: &str = "GetTextMetricsA";
    if let Some(font) = measured_of(ctx, dc) {
        let mut bytes: Vec<u8> = font.wide.iter().take(11).flat_map(|word| word.to_le_bytes()).collect();
        bytes.extend_from_slice(&font.tail);
        return written_true(ctx, API, out, &bytes);
    }
    if let Some((ttf, logical)) = memfont_of(ctx.dll(), dc) {
        let (longs, italic) = memfont_longs(API, ttf, logical)?;
        let bytes = wire::textmetrica_bytes(longs, [0x20, 0xff, 0x80, 0x20, italic, 0, 0, 0, 0]);
        return written_true(ctx, API, out, &bytes);
    }
    if let Some((face, logical)) = sysfont_of(ctx.dll(), dc) {
        let m = system::metrics(&ctx.dll().system, face, logical).map_err(|error| system_error(API, error))?;
        let longs = system_longs(&m);
        let [first, last, default, brk] = system::chars(m.char_range, face.code_page).ok_or_else(|| system_error(API, system::SystemError::Unmeasured))?;
        let bytes = wire::textmetrica_bytes(longs, [first, last, default, brk, 0, 0, 0, m.pitch_and_family, m.charset]);
        return written_true(ctx, API, out, &bytes);
    }
    if let Some(reply) = refuse_null_dc(ctx, dc)? {
        return Ok(reply);
    }
    default_font(ctx.dll(), API, dc)?;
    let bytes = wire::textmetrica_bytes(metrics::METRICS.map(i64::from), metrics::METRIC_BYTES);
    written_true(ctx, API, out, &bytes)
}

/// 登録したフォントの TEXTMETRIC の 11 個の LONG と斜体のバイト ([`truetype::metrics`](super::text::truetype::metrics)、overhang 0、縦横比 96)。
///
/// # 契約
/// - 拒む: 大きさが決まらなければ `api` の FontSizeUndetermined
/// - 後: (LONG、斜体なら 255 で他は 0) @test(sake::guests gdifont::the_default_host_matches_windows) @test(sake::guests fontfilew_matches_japanese_windows)
///
/// 篩型で絞らない: フォントはどの値でも (寸法を引くだけ)
#[flux_rs::spec(fn(&str, &ttf::Ttf, &font::Font) -> Result<([i64; 11], u8), End>)]
fn memfont_longs(api: &'static str, ttf: &ttf::Ttf, logical: &font::Font) -> Result<([i64; 11], u8), End> {
    let m = super::text::truetype::metrics(ttf, logical).ok_or(unsupported(api, Gdi32Case::FontSizeUndetermined))?;
    let italic = if m[8] == 0 { 0 } else { 0xFF };
    Ok(([m[0], m[1], m[2], m[3], m[4], m[5], m[6], m[7], 0, 96, 96], italic))
}

/// 機械のフォントの TEXTMETRIC の 11 個の LONG (行間と overhang は 0、縦横比 96)。
///
/// # 契約
/// - 後: 寸法 `m` を並べた LONG @test(sake::guests sysfont::the_default_host_matches_windows) @test(sake::guests fontfilew_matches_japanese_windows)
///
/// 篩型で絞らない: 寸法はどの値でも (並べるだけ)
#[flux_rs::spec(fn(&system::Metrics) -> [i64; 11])]
fn system_longs(m: &system::Metrics) -> [i64; 11] {
    [m.height, m.ascent, m.descent, m.internal, 0, m.average, m.maximum, m.weight, 0, 96, 96].map(i64::from)
}

/// GetTextMetricsW: TEXTMETRICW (Windows 実機 guest/fontfilew.ja-golden の metrics)。
///
/// # 契約
/// - 拒む: NULL でも DC でもないハンドル、登録したフォントでも機械のフォントでもないフォント (既定のフォントも測っていない)、
///   OS/2 の無い登録したフォント、[`system::wide_chars`]・[`system::pitch_and_family`] の測っていない面と文字集合、
///   機械のフォントの [`system::metrics`] の拒むもの、書けない出力先なら `End`
/// - 後: NULL の DC は ERROR_INVALID_HANDLE で FALSE。他は TEXTMETRICW の 60 バイトを書いて TRUE: LONG は GetTextMetricsA と同じ
///   (登録したフォントの太さ 0 は OS/2 の usWeightClass)、文字は [`system::wide_chars`]、形は [`system::pitch_and_family`]
///   (機械のフォントは GetTextMetricsA と同じ)、文字集合は頼んだもの、padding は 0。最後のエラーは変えない @test(sake::guests fontfilew_matches_japanese_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 最後のエラーを書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdi>, (u32, u32)) -> Result<Reply, End>)]
fn get_text_metrics_w(ctx: &mut Ctx<'_, '_, Gdi>, (dc, out): (u32, u32)) -> Result<Reply, End> {
    const API: &str = "GetTextMetricsW";
    let unmeasured = || unsupported(API, Gdi32Case::UnmeasuredWideMetrics);
    if let Some(font) = measured_of(ctx, dc) {
        return written_true(ctx, API, out, &crate::guest::le_bytes(&font.wide));
    }
    if let Some((ttf, logical)) = memfont_of(ctx.dll(), dc) {
        let os2 = ttf.os2.ok_or_else(unmeasured)?;
        let (mut longs, italic) = memfont_longs(API, ttf, logical)?;
        if logical.weight() == 0 {
            longs[7] = i64::from(os2.weight);
        }
        let code_page = ctx.core().code_page;
        let chars = system::wide_chars(os2.char_range, logical.charset(), code_page).ok_or_else(unmeasured)?;
        let pitch = system::pitch_and_family(os2.panose, ttf.fixed_pitch, code_page).ok_or_else(unmeasured)?;
        let bytes = wire::textmetricw_bytes(longs, chars, [italic, 0, 0, pitch, logical.charset()]);
        return written_true(ctx, API, out, &bytes);
    }
    if let Some((face, logical)) = sysfont_of(ctx.dll(), dc) {
        let code_page = ctx.core().code_page;
        let m = system::metrics(&ctx.dll().system, face, logical).map_err(|error| system_error(API, error))?;
        let longs = system_longs(&m);
        let chars = system::wide_chars(m.char_range, m.charset, code_page).ok_or_else(unmeasured)?;
        let bytes = wire::textmetricw_bytes(longs, chars, [0, 0, 0, m.pitch_and_family, m.charset]);
        return written_true(ctx, API, out, &bytes);
    }
    if let Some(reply) = refuse_null_dc(ctx, dc)? {
        return Ok(reply);
    }
    default_font(ctx.dll(), API, dc)?;
    Err(unmeasured())
}

/// # 契約
/// - 拒む: NULL でも DC でもないハンドル、既定でもメモリのフォントでも機械のフォントでもないフォント、負の長さ、読めない文字列、制御文字 (0x00-0x1F・0x7F)、
///   機械のフォントの [`system_codes`] の拒む文字と文字の間隔 (測っていない)、書けない出力先なら `End`
/// - 後: 機械のフォントは各々の文字の [`system::advance`] の和と、空でなければ em の画素の数 (Windows 実機 guest/sysfont.golden の letters・guest/textstrike.golden)。
///   NULL の DC は ERROR_INVALID_HANDLEで FALSE。他は文字列の幅 (ASCII の幅の表の和。cp932 の lead byte と続くバイトの対は一律 16、0x80-0xFF の単バイトは測った表。文字の間隔が 0 でなければ文字ごとに間隔を足す) と高さ (空でなければ 18、空なら 0) を SIZE に書いて TRUE。長さは `len` の文字まで。最後のエラーは変えない @test(sake::guests gditext::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 最後のエラーを書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdi>, (u32, u32, u32, u32)) -> Result<Reply, End>)]
fn get_text_extent_point32_a(ctx: &mut Ctx<'_, '_, Gdi>, (dc, text, len, out): (u32, u32, u32, u32)) -> Result<Reply, End> {
    const API: &str = "GetTextExtentPoint32A";
    if dc == 0 {
        return ctx.fail(WinError::INVALID_HANDLE, 0);
    }
    let bytes = read_text(ctx, API, text, len)?;
    let (width, height) = text_extent(ctx.dll(), API, dc, &bytes)?;
    let height = if len == 0 { 0 } else { height };
    abi::write_bytes(ctx.core().process, ctx.env(), Va::new(out), &wire::size_bytes(width, height)).or_unsupported(API, Gdi32Case::UnwritableOut)?;
    Ok(Reply::Return(1))
}

/// DC `dc` の選んだフォントでの文字列 `bytes` の幅と、文字の高さ (TEXTMETRICA の tmHeight)。
///
/// # 契約
/// - 拒む: DC でないハンドル、既定でもメモリのフォントでも機械のフォントでもないフォント、制御文字 (0x00-0x1F・0x7F)、
///   機械のフォントの [`system_codes`] の拒む文字と文字の間隔 (測っていない) なら `End`
/// - 後: 幅は、機械のフォントは各々の文字の [`system::advance`] の和 (Windows 実機 guest/sysfont.golden の letters)、既定のフォントは ASCII の幅の表の和
///   (cp932 の lead byte と続くバイトの対は一律 16、0x80-0xFF の単バイトは測った表。文字の間隔が 0 でなければ文字ごとに間隔を足す)。空の文字列は 0。高さは文字列に依らない @test(sake::guests gditext::the_default_host_matches_windows) @test(sake::guests drawtext::the_default_host_matches_windows)
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: ハンドルはどの値でも (表を引くだけ)
#[flux_rs::spec(fn(&Gdi, &str, u32, &[u8]) -> Result<(i32, i32), End>)]
pub(in crate::win) fn text_extent(gdi: &Gdi, api: &'static str, dc: u32, bytes: &[u8]) -> Result<(i32, i32), End> {
    let too_wide = |_| unsupported(api, Gdi32Case::TooWide);
    if let Some((ttf, logical)) = memfont_of(gdi, dc) {
        let extra = i64::from(dc_ref_of(gdi, api, dc)?.attributes.extra);
        let width = if bytes.is_empty() { 0 } else {
            metrics::measure_memfont(ttf, logical, bytes, extra, false).map_err(|error| memfont_error(api, error))?.width
        };
        let measured = super::text::truetype::metrics(ttf, logical).ok_or(unsupported(api, Gdi32Case::FontSizeUndetermined))?;
        let height = measured.first().copied().unwrap_or(0);
        return Ok((i32::try_from(width).map_err(too_wide)?, i32::try_from(height).map_err(too_wide)?));
    }
    if let Some((face, logical)) = sysfont_of(gdi, dc) {
        if dc_ref_of(gdi, api, dc)?.attributes.extra != 0 {
            return Err(unsupported(api, Gdi32Case::UnmeasuredSystemFont));
        }
        let mut width = 0i32;
        for code in system_codes(api, face, logical, bytes)? {
            let advance = system::advance(&gdi.system, face, logical, code).map_err(|error| system_error(api, error))?;
            width = width.checked_add(advance).ok_or(unsupported(api, Gdi32Case::TooWide))?;
        }
        return Ok((width, system::height(&gdi.system, face, logical).map_err(|error| system_error(api, error))?));
    }
    default_font(gdi, api, dc)?;
    let extra = dc_ref_of(gdi, api, dc)?.attributes.extra;
    let (width, chars) = if bytes.is_empty() { (0, 0) } else {
        let measured = metrics::measure_system(bytes, false).ok_or(unsupported(api, Gdi32Case::ControlCharacter))?;
        (measured.width, measured.chars)
    };
    let spaced = width.wrapping_add(u32::from_le_bytes(extra.to_le_bytes()).wrapping_mul(chars));
    Ok((spaced.cast_signed(), metrics::HEIGHT.cast_signed()))
}

/// 測る文字列 `text` の `len` バイト。
///
/// # 契約
/// - 拒む: 負の長さか、読めない文字列なら `End`
/// - 後: 文字列のバイト (長さ 0 なら番地を読まずに空) @test(sake::guests gditext::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 文字列を読むために借りる
///
/// 篩型で絞らない: 番地や長さはどの値でも (受け取って読むだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdi>, &str, u32, u32) -> Result<Vec<u8>, End>)]
fn read_text(ctx: &mut Ctx<'_, '_, Gdi>, api: &'static str, text: u32, len: u32) -> Result<Vec<u8>, End> {
    if len & 0x8000_0000 != 0 {
        return Err(unsupported(api, Gdi32Case::NegativeLength));
    }
    if len == 0 {
        return Ok(Vec::new());
    }
    let len = usize::try_from(len).map_err(|_| unsupported(api, Gdi32Case::TooWide))?;
    abi::read_vec(ctx.core().process, ctx.env(), Va::new(text), len).or_unsupported(api, Gdi32Case::UnreadableString)
}

/// GetTextExtentPoint32W: UTF-16 の文字列の幅と高さ。
///
/// Windows 実機 (guest/fonttrial.golden): NULL の DC は ERROR_INVALID_PARAMETER で FALSE (GetTextExtentPoint32A と違う)。
/// 空でない文字列の成功は最後のエラーを 0 にし、空なら変えない (Windows は ASCII だけの文字列では、実行によって
/// 元のままにもする)。
///
/// # 契約
/// - 拒む: DC でないハンドル、機械のフォントでないフォント、文字の間隔、負の長さ、読めない文字列、制御文字と
///   サロゲートと面に無い文字、書けない出力先なら `End`
/// - 後: NULL の DC は何も書かずに FALSE。他は文字ごとの幅 ([`system::advance`]) の和と行の高さ
///   (空なら 0) を SIZE に書いて TRUE @test(sake::guests fonttrial::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — SIZE を書いた後で最後のエラーを書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdi>, (u32, u32, u32, u32)) -> Result<Reply, End>)]
fn get_text_extent_point32_w(ctx: &mut Ctx<'_, '_, Gdi>, (dc, text, len, out): (u32, u32, u32, u32)) -> Result<Reply, End> {
    const API: &str = "GetTextExtentPoint32W";
    if dc == 0 {
        return ctx.fail(WinError::INVALID_PARAMETER, 0);
    }
    if len & 0x8000_0000 != 0 {
        return Err(unsupported(API, Gdi32Case::NegativeLength));
    }
    if dc_ref_of(ctx.dll(), API, dc)?.attributes.extra != 0 || memfont_of(ctx.dll(), dc).is_some() {
        return Err(unsupported(API, Gdi32Case::UnmeasuredSystemFont));
    }
    let bytes = usize::try_from(len).ok().and_then(|len| len.checked_mul(2)).ok_or(unsupported(API, Gdi32Case::TooWide))?;
    let text = if bytes == 0 { Vec::new() } else { abi::read_vec(ctx.core().process, ctx.env(), Va::new(text), bytes).or_unsupported(API, Gdi32Case::UnreadableString)? };
    let (face, logical) = sysfont_of(ctx.dll(), dc).ok_or(unsupported(API, Gdi32Case::UnmeasuredSystemFont))?;
    let mut width = 0i32;
    for unit in text.as_chunks::<2>().0.iter().map(|unit| u16::from_le_bytes(*unit)) {
        match unit {
            0..=0x1F | 0x7F => return Err(unsupported(API, Gdi32Case::ControlCharacter)),
            0xD800..=0xDFFF => return Err(unsupported(API, Gdi32Case::UnmeasuredCharacter)),
            _ => {}
        }
        let one = system::advance(&ctx.dll().system, face, logical, u32::from(unit)).map_err(|error| system_error(API, error))?;
        width = width.checked_add(one).ok_or(unsupported(API, Gdi32Case::TooWide))?;
    }
    let height = system::height(&ctx.dll().system, face, logical).map_err(|error| system_error(API, error))?;
    let size = wire::size_bytes(width, if bytes == 0 { 0 } else { height });
    abi::write_bytes(ctx.core().process, ctx.env(), Va::new(out), &size).or_unsupported(API, Gdi32Case::UnwritableOut)?;
    if bytes != 0 {
        ctx.set_last_error(WinError::SUCCESS)?;
    }
    Ok(Reply::Return(1))
}

/// 幅の範囲を確かめて `first` から `last` までの数を返す。
///
/// # 契約
/// - 拒む: NULL でも DC でもないハンドルは `fail`、既定でないフォント、逆の範囲、測っていない文字の番号なら `End`
/// - 後: 範囲の文字の数 (両端を含む)
/// - 変える: なし
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: 番地や語はどの値でも (ゲストのメモリを読み書きするだけ)
#[flux_rs::spec(fn(&Ctx<Gdi>, &str, u32, u32, u32) -> Result<u32, End>)]
fn width_range(ctx: &Ctx<'_, '_, Gdi>, api: &'static str, dc: u32, first: u32, last: u32) -> Result<u32, End> {
    default_font(ctx.dll(), api, dc)?;
    if last < first {
        return Err(unsupported(api, Gdi32Case::ReversedRange));
    }
    let count = last.wrapping_sub(first).wrapping_add(1);
    for code in first..=last {
        if metrics::charcode_width(code).is_none() {
            return Err(unsupported(api, Gdi32Case::UnmeasuredCharacter));
        }
    }
    Ok(count)
}

/// # 契約
/// - 拒む: NULL でも DC でもないハンドル、既定でもメモリのフォントでも機械のフォントでもないフォント、逆の範囲、測っていない文字の番号
///   (機械のフォントは 0x20-0x7E の他)、書けない出力先なら `End`
/// - 後: NULL の DC は ERROR_INVALID_HANDLE で FALSE。他は `first` から `last` までの幅を DWORD の列に書いて TRUE (1 バイトはそのバイトの幅、cp932 の対は 16。
///   機械のフォントは [`system::advance`]、Windows 実機 guest/sysfont.golden の widths)。最後のエラーは変えない @test(sake::guests gditext::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 最後のエラーを書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdi>, (u32, u32, u32, u32)) -> Result<Reply, End>)]
fn get_char_width32_a(ctx: &mut Ctx<'_, '_, Gdi>, (dc, first, last, out): (u32, u32, u32, u32)) -> Result<Reply, End> {
    const API: &str = "GetCharWidth32A";
    if let Some((ttf, logical)) = memfont_of(ctx.dll(), dc) {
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
        return written_true(ctx, API, out, &bytes);
    }
    if let Some((face, logical)) = sysfont_of(ctx.dll(), dc) {
        if last < first {
            return Err(unsupported(API, Gdi32Case::ReversedRange));
        }
        let mut bytes = Vec::new();
        for code in first..=last {
            bytes.extend_from_slice(&system_advance(ctx.dll(), API, face, logical, code)?.to_le_bytes());
        }
        return written_true(ctx, API, out, &bytes);
    }
    if let Some(reply) = refuse_null_dc(ctx, dc)? {
        return Ok(reply);
    }
    let count = width_range(ctx, API, dc, first, last)?;
    let mut bytes = Vec::new();
    for code in first..=last {
        bytes.extend_from_slice(&metrics::charcode_width(code).unwrap_or_default().to_le_bytes());
    }
    let expect = usize::try_from(count).unwrap_or_default().saturating_mul(4);
    if bytes.len() != expect || abi::write_bytes(ctx.core().process, ctx.env(), Va::new(out), &bytes).or_none()?.is_none() {
        return Err(unsupported(API, Gdi32Case::UnwritableOut));
    }
    Ok(Reply::Return(1))
}

/// # 契約
/// - 拒む: NULL でも DC でもないハンドル、既定でないフォント、逆の範囲、測っていない文字の番号、書けない出力先なら `End`
/// - 後: NULL の DC は ERROR_INVALID_HANDLE で FALSE。他は `first` から `last` までの ABC (前の隙間 0・幅・後の隙間 0) を ABC の列に書いて TRUE。最後のエラーは変えない @test(sake::guests gditext::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 最後のエラーを書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdi>, (u32, u32, u32, u32)) -> Result<Reply, End>)]
fn get_char_abc_widths_a(ctx: &mut Ctx<'_, '_, Gdi>, (dc, first, last, out): (u32, u32, u32, u32)) -> Result<Reply, End> {
    const API: &str = "GetCharABCWidthsA";
    if let Some((ttf, logical)) = memfont_of(ctx.dll(), dc) {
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
        return written_true(ctx, API, out, &bytes);
    }
    if let Some(reply) = refuse_null_dc(ctx, dc)? {
        return Ok(reply);
    }
    let _count = width_range(ctx, API, dc, first, last)?;
    let mut bytes = Vec::new();
    for code in first..=last {
        bytes.extend_from_slice(&0u32.to_le_bytes());
        bytes.extend_from_slice(&metrics::charcode_width(code).unwrap_or_default().to_le_bytes());
        bytes.extend_from_slice(&0u32.to_le_bytes());
    }
    written_true(ctx, API, out, &bytes)
}

/// # 契約
/// - 拒む: NULL でも DC でもないハンドル、既定でないフォント、負の長さ、読めない文字列、制御文字、書けない出力先なら `End`
/// - 後: NULL の DC は ERROR_INVALID_HANDLE で FALSE。fit が NULL でなければ最大の幅に収まるバイト数を `fit` に、各バイトまでの累積の幅 (2 バイト文字は両バイトに同じ値) を収まる分だけ `partial` に。fit が NULL なら最大の幅は無視する。文字列全体の幅と高さを `size` に書いて TRUE。fit と partial は NULL でもよい。size が NULL なら FALSE。最後のエラーは変えない @test(sake::guests gditext::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 最後のエラーを書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdi>, (u32, u32, u32, u32, u32, u32, u32)) -> Result<Reply, End>)]
fn get_text_extent_ex_point_a(ctx: &mut Ctx<'_, '_, Gdi>, (dc, text, len, maxwidth, fit, partial, size): (u32, u32, u32, u32, u32, u32, u32)) -> Result<Reply, End> {
    const API: &str = "GetTextExtentExPointA";
    if dc == 0 {
        return ctx.fail(WinError::INVALID_HANDLE, 0);
    }
    if memfont_of(ctx.dll(), dc).is_none() {
        default_font(ctx.dll(), API, dc)?;
    }
    if size == 0 {
        return ctx.fail(WinError::INVALID_PARAMETER, 0);
    }
    let bytes = read_text(ctx, API, text, len)?;
    let cumulative = fit != 0 || partial != 0;
    let (total, height, widths) = if let Some((ttf, logical)) = memfont_of(ctx.dll(), dc) {
        let extra = i64::from(dc_ref_of(ctx.dll(), API, dc)?.attributes.extra);
        let measured = metrics::measure_memfont(ttf, logical, &bytes, extra, cumulative).map_err(|error| memfont_error(API, error))?;
        let m = super::text::truetype::metrics(ttf, logical).ok_or(unsupported(API, Gdi32Case::FontSizeUndetermined))?;
        (measured.width, m.first().copied().unwrap_or(0), measured.cumulative_by_byte)
    } else {
        let measured = metrics::measure_system(&bytes, cumulative).ok_or(unsupported(API, Gdi32Case::ControlCharacter))?;
        (i64::from(measured.width.cast_signed()), i64::from(metrics::HEIGHT), measured.cumulative_by_byte)
    };
    let fitted = if fit == 0 {
        len
    } else if maxwidth.cast_signed() < 0 {
        0
    } else {
        u32::try_from(widths.iter().take_while(|v| **v <= i64::from(maxwidth)).count()).unwrap_or(u32::MAX)
    };
    if fit != 0 && abi::write_bytes(ctx.core().process, ctx.env(), Va::new(fit), &fitted.to_le_bytes()).or_none()?.is_none() {
        return Err(unsupported(API, Gdi32Case::UnwritableOut));
    }
    if partial != 0 {
        let count = usize::try_from(fitted).unwrap_or_default();
        let mut bytes = Vec::new();
        for value in widths.iter().take(count) {
            bytes.extend_from_slice(&i32::try_from(*value).unwrap_or(0).to_le_bytes());
        }
        abi::write_bytes(ctx.core().process, ctx.env(), Va::new(partial), &bytes).or_unsupported(API, Gdi32Case::UnwritableOut)?;
    }
    let height = if len == 0 { 0 } else { i32::try_from(height).unwrap_or(0) };
    let size_bytes = wire::size_bytes(i32::try_from(total).unwrap_or(0), height);
    abi::write_bytes(ctx.core().process, ctx.env(), Va::new(size), &size_bytes).or_unsupported(API, Gdi32Case::UnwritableOut)?;
    Ok(Reply::Return(1))
}

/// 族の名前 (UTF-16、NUL か終わりまで) の ASCII のバイト (GetTextFaceA が書く書体の名前)。
///
/// # 契約
/// - 拒む: NUL の前に ASCII でない字があれば `None`
/// - 後: NUL の前の各々の字を 1 バイトにした並び (Windows 実機 guest/dialog.golden の probe.face) @test(sake::guests dialog::the_default_host_matches_windows) @kani(gdi_face_ascii)
///
/// 篩型で絞らない: 長さはどの値でも (写すだけ)
#[must_use]
#[flux_rs::spec(fn(&[u16]) -> Option<Vec<u8>>)]
pub fn ascii_face(family: &[u16]) -> Option<Vec<u8>> {
    let mut bytes = Vec::new();
    for &unit in family {
        if unit == 0 {
            break;
        }
        bytes.push(u8::try_from(unit).ok().filter(u8::is_ascii)?);
    }
    Some(bytes)
}

/// # 契約
/// - 拒む: NULL でも DC でもないハンドル、既定でもメモリのフォントでも機械のフォントでもないフォント、ASCII でないメモリのフォントの名前、
///   [`system::text_face`] の拒むもの、0 の大きさ、書けない出力先なら `End`
/// - 後: NULL の DC は ERROR_INVALID_HANDLE で 0。他はフォントの名前 (既定のフォントは "System"、メモリのフォントはその族の名前、機械のフォントは [`system::text_face`]) を大きさ -1 までの長さで NUL 終わりで書いて、書いた長さ (NUL は数えない) を返す。最後のエラーは変えない @test(sake::guests gditext::the_default_host_matches_windows) @test(sake::guests dialog::the_default_host_matches_windows) @test(sake::guests sysfont::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 最後のエラーを書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdi>, (u32, u32, u32)) -> Result<Reply, End>)]
fn get_text_face_a(ctx: &mut Ctx<'_, '_, Gdi>, (dc, size, out): (u32, u32, u32)) -> Result<Reply, End> {
    const API: &str = "GetTextFaceA";
    const SYSTEM: &[u8] = b"System";
    if dc == 0 {
        return ctx.fail(WinError::INVALID_HANDLE, 0);
    }
    // メモリのフォントは、登録したフォントの族の名前 (Windows 実機 guest/dialog.golden の probe.face)。
    let face = if let Some((ttf, _)) = memfont_of(ctx.dll(), dc) {
        ascii_face(&ttf.family).ok_or(unsupported(API, Gdi32Case::NonAsciiCharacter))?
    } else if let Some((face, logical)) = sysfont_of(ctx.dll(), dc) {
        system::text_face(&ctx.dll().system, face, logical).map_err(|error| system_error(API, error))?
    } else {
        default_font(ctx.dll(), API, dc)?;
        SYSTEM.to_vec()
    };
    let face = face.as_slice();
    if size == 0 {
        return Err(unsupported(API, Gdi32Case::ZeroSize));
    }
    let room = usize::try_from(size).unwrap_or_default().saturating_sub(1);
    let shown = room.min(face.len());
    let mut bytes = Vec::with_capacity(shown.saturating_add(1));
    bytes.extend_from_slice(face.get(..shown).unwrap_or(&[]));
    bytes.push(0);
    abi::write_bytes(ctx.core().process, ctx.env(), Va::new(out), &bytes).or_unsupported(API, Gdi32Case::UnwritableOut)?;
    Ok(Reply::Return(u32::try_from(shown).unwrap_or_default()))
}

/// GetGlyphOutlineA: グリフのアウトライン (GGO_BITMAP ではビットマップ)。
///
/// # 契約
/// - 拒む: GGO_BITMAP でない形式、メモリのフォントでないフォント、ASCII 外の文字、走査変換できないグリフ、書けない出力先なら `End`
/// - 後: 必要なバイト数を返す。バッファが足りればビットマップを、gm が NULL でなければ GLYPHMETRICS を書く @test(sake::guests gdifont::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdi>, (u32, u32, u32, u32, u32, u32, u32)) -> Result<Reply, End>)]
fn get_glyph_outline_a(ctx: &mut Ctx<'_, '_, Gdi>, (dc, ch, format, gm, size, buf, matrix): (u32, u32, u32, u32, u32, u32, u32)) -> Result<Reply, End> {
    const API: &str = "GetGlyphOutlineA";
    let Some((font, logical)) = memfont_of(ctx.dll(), dc) else {
        let code_page = ctx.core().code_page;
        let charset = match sysfont_of(ctx.dll(), dc) {
            Some((face, logical)) => system::charset(logical.charset(), face.code_page).ok_or(unsupported(API, Gdi32Case::UnmeasuredSystemFont))?,
            None => system::dialog_charset(code_page),
        };
        let Some(code) = system::Spelled::of(ch, charset).code(charset) else {
            return ctx.fail(WinError::INVALID_PARAMETER, 0);
        };
        return glyphform::answered(ctx, API, code, glyphform::Asked { dc, format, metrics: gm, size, buffer: buf, matrix });
    };
    if format != 1 {
        return Err(unsupported(API, Gdi32Case::OtherGlyphFormat));
    }
    if ch > 0xFF {
        return Err(unsupported(API, Gdi32Case::NonAsciiCharacter));
    }
    let Some(outline) = super::text::truetype::glyph_outline(font, logical, ch) else {
        return Err(unsupported(API, Gdi32Case::GlyphNotScanConvertible));
    };
    let super::text::truetype::Outline { need, bx, by, ox, oy, inc, bits } = outline;
    let gmb = wire::glyphmetrics_bytes(bx, by, ox, oy, inc);
    if gm != 0 && abi::write_bytes(ctx.core().process, ctx.env(), Va::new(gm), &gmb).or_none()?.is_none() {
        return Err(unsupported(API, Gdi32Case::UnwritableGlyphMetrics));
    }
    if buf != 0 && u64::from(size) >= u64::try_from(need).unwrap_or(0) && !bits.is_empty() && abi::write_bytes(ctx.core().process, ctx.env(), Va::new(buf), &bits).or_none()?.is_none() {
        return Err(unsupported(API, Gdi32Case::UnwritableBitmap));
    }
    ctx.fail(WinError::SUCCESS, u32::try_from(need).unwrap_or(0))
}
