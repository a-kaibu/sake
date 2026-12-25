//! テキストの計測 API: Win32 の引数・メモリ・エラーの層 (guest/gditext.golden)。
//!
//! グリフは描けないが、既定のフォント (SYSTEM_FONT) の大きさと文字の幅は実機で測った。
//! 幅は文字ごとの和で、ASCII は 1 文字ずつ測った表、cp932 の 2 バイト文字 (lead byte に続く対) は
//! 一律 16、0x80-0xFF の単バイト (半角カナなど) も 1 バイトずつ測った表。高さは空でなければ
//! tmHeight の 18 (空なら 0)。制御文字 (0x00-0x1F・0x7F) と既定でないフォントは測っていないので拒む。

pub mod font;
use sake_num::Clamped;
pub use sake_font::{design, sysface, ttf};
use crate::win::args::{DataLength, Extent, Hdc, Number};
use sake_font::{bytecode, cleartype, strike};
pub mod fontlist;
pub mod fontfile;
pub(crate) mod outlinetm;
pub(crate) mod draw;
pub(crate) mod truetype;
mod substitute;
pub mod system;
pub(in crate::win) mod raster;
pub(crate) mod outline;
pub(crate) mod widths;
pub(crate) mod extents;
pub(crate) mod tables;
pub(crate) mod glyphform;
pub(in crate::win) mod letter;

use crate::run::CodePage;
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
pub(super) mod metrics;
pub mod smooth;
mod language;

use self::raster::raster_of;
use self::language::get_font_language_info;
use self::measured::measured_of;
use crate::end::End;
use crate::win::api::{Api, api, unsupported};
use crate::win::error::WinError;
use crate::win::Reply;

/// テキストの計測の関数。
pub static APIS: [Api; 7] = [
    api!(Gdi32, "GetTextMetricsA", get_text_metrics_a),
    api!(Gdi32, "GetTextMetricsW", get_text_metrics_w),
    api!(Gdi32, "GetTextExtentPoint32A", get_text_extent_point32_a),
    api!(Gdi32, "GetTextExtentExPointA", get_text_extent_ex_point_a),
    api!(Gdi32, "GetTextFaceA", get_text_face_a),
    api!(Gdi32, "GetGlyphOutlineA", get_glyph_outline_a),
    api!(Gdi32, "GetFontLanguageInfo", get_font_language_info),
];

/// SYSTEM_FONT の番号。
const SYSTEM_FONT: u32 = 13;
/// 既定のフォントの文字の高さ (tmHeight)。点の文字のファイルを添えていなくても決まる。
///
/// # 契約
/// - 後: 932 のプロセスは 18、1252 のプロセスは 16 @test(sake::guests gditext_matches_japanese_windows) @test(sake::guests qlieconf::the_default_host_matches_windows)
pub(in crate::win) const fn default_height(code_page: CodePage) -> i32 {
    match code_page {
        CodePage::Japanese => metrics::HEIGHT.cast_signed(),
        CodePage::Western => 16,
    }
}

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

/// 字を測るか描ける DC。写像が平行移動でない DC の字は、論理の単位の寸法を持たないので作れない。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct TextDc(u32);

impl TextDc {
    /// # 契約
    /// - 拒む: 伸縮・裏返し・世界の変換のある DC なら `Unsupported`
    /// - 後: それ以外のハンドル (NULL と DC でないものを含む) はそのまま持つ @test(sake::guests gdixform::the_default_host_matches_windows)
    /// - 変える: なし
    pub(super) fn new(gdi: &Gdi, api: &'static str, dc: u32) -> Result<Self, End> {
        match gdi.dc_ref(crate::win::gdi32::Hgdi(dc)) {
            Some(state) => state.shift(api).map(|_| Self(dc)),
            None => Ok(Self(dc)),
        }
    }

    /// DC のハンドル。
    pub(super) const fn handle(self) -> u32 {
        self.0
    }
}

/// DC に選んだフォントがメモリのフォントなら、(読んだフォントと論理フォント) の参照。
///
/// # 契約
/// - 拒む: なし
/// - 後: メモリのフォントに対応づいていれば参照、なければ (NULL の DC も) `None` @test(sake::guests gdifont::the_default_host_matches_windows)
///
/// 篩型で絞らない: 番号や語はどの値でも (表を引くか写すだけ)
pub(super) fn memfont_of(gdi: &Gdi, dc: TextDc) -> Option<(&super::text::ttf::Ttf, &super::text::font::Font)> {
    let dc = dc.handle();
    if dc == 0 {
        return None;
    }
    let state = gdi.dc_ref(Hgdi(dc))?;
    let object = gdi.get(state.font.handle())?;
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
pub(super) fn sysfont_of(gdi: &Gdi, dc: TextDc) -> Option<(system::SystemFace, &font::Font)> {
    let dc = dc.handle();
    if dc == 0 {
        return None;
    }
    let state = gdi.dc_ref(Hgdi(dc))?;
    let super::Object::Font(logical, super::Life::Live) = gdi.get(state.font.handle())? else {
        return None;
    };
    match logical.bound {
        font::Bound::System(face) => Some((face, logical)),
        font::Bound::Nothing | font::Bound::Memory(_) => None,
    }
}

/// `dc` に選んだ機械のフォントのうち、寸法も表もその面から引けるもの。
///
/// # 契約
/// - 拒む: 寸法と表が別の書体 (Tahoma) の MS Shell Dlg 2 なら `End`
/// - 後: 機械のフォントなら面と論理フォント、他のフォントなら `None` @test(sake::guests textwide::the_default_host_matches_windows)
///
/// 篩型で絞らない: 番号はどの値でも (表を引くだけ)
pub(super) fn own_face_of<'a>(gdi: &'a Gdi, api: &'static str, dc: TextDc) -> Result<Option<(system::SystemFace, &'a font::Font)>, End> {
    match sysfont_of(gdi, dc) {
        Some((face, _)) if face.choice == system::Choice::Shell => Err(unsupported(api, Gdi32Case::UnmeasuredSystemFont)),
        found => Ok(found),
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

/// 機械のフォントで測るか描く文字列 `text` の符号位置。
///
/// # 契約
/// - 拒む: 制御文字 (0x00-0x1F・0x7F) は ControlCharacter、[`system::charset`] が SHIFTJIS_CHARSET でない文字集合の 0x80 以上は NonAsciiCharacter
/// - 後: [`system::charset`] が SHIFTJIS_CHARSET なら 932 のバイトの文字 (文字の無い組は U+30FB)、他は ASCII の文字 @test(sake::guests textsys::the_default_host_matches_windows) @test(sake::guests textstrike::the_default_host_matches_windows)
/// - 変える: なし
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: 切れ端はどの長さでも (読むだけ)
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
fn default_font(gdi: &Gdi, api: &'static str, dc: TextDc) -> Result<(), End> {
    let state = dc_ref_of(gdi, api, dc.handle())?;
    let stock = gdi.stock(SYSTEM_FONT).ok_or(crate::win::state("標準の SYSTEM_FONT"))?;
    if state.font.handle() != stock {
        return Err(unsupported(api, Gdi32Case::NonDefaultFont));
    }
    Ok(())
}

/// `dc` に既定のフォント (SYSTEM_FONT) が選んであるか。
///
/// # 契約
/// - 後: DC に SYSTEM_FONT が選んであれば真 @test(sake::guests westfont::the_default_host_matches_windows)
fn is_stock(gdi: &Gdi, dc: TextDc) -> bool {
    match (gdi.dc_ref(crate::win::gdi32::Hgdi(dc.handle())), gdi.stock(SYSTEM_FONT)) {
        (Some(state), Some(stock)) => state.font.handle() == stock,
        _ => false,
    }
}

/// メモリフォントの計測を止めた理由を API の拒否にする。
fn memfont_error(api: &'static str, error: metrics::MemfontError) -> End {
    match error {
        metrics::MemfontError::NonAscii => unsupported(api, Gdi32Case::NonAsciiCharacter),
        metrics::MemfontError::Unsized => unsupported(api, Gdi32Case::FontSizeUndetermined),
        metrics::MemfontError::Overflow => unsupported(api, Gdi32Case::TooWide),
        metrics::MemfontError::NoOutline => unsupported(api, Gdi32Case::GlyphWithoutOutline),
        metrics::MemfontError::LinkedHeight => unsupported(api, Gdi32Case::LinkedFontGlyph),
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
#[flux_rs::spec(fn(&mut Ctx<Gdi>, (Hdc, Va)) -> Result<Reply, End>)]
fn get_text_metrics_a(ctx: &mut Ctx<'_, '_, Gdi>, (dc, out): (Hdc, Va)) -> Result<Reply, End> {
    const API: &str = "GetTextMetricsA";
    if let Some(font) = measured_of(ctx, dc.0) {
        let mut bytes: Vec<u8> = font.wide.iter().take(11).flat_map(|word| word.to_le_bytes()).collect();
        bytes.extend_from_slice(&font.tail);
        return written_true(ctx, API, out.get(), &bytes);
    }
    if let Some((ttf, logical)) = memfont_of(ctx.dll(), TextDc::new(ctx.dll(), API, dc.0)?) {
        let (longs, italic) = memfont_longs(API, ttf, logical)?;
        let bytes = wire::textmetrica_bytes(wire::longs(longs).ok_or(unsupported(API, Gdi32Case::TooWide))?, [0x20, 0xff, 0x80, 0x20, italic, 0, 0, 0, 0]);
        return written_true(ctx, API, out.get(), &bytes);
    }
    if let Some((face, logical)) = sysfont_of(ctx.dll(), TextDc::new(ctx.dll(), API, dc.0)?) {
        let m = system::metrics(&ctx.dll().system, face, logical).map_err(|error| system_error(API, error))?;
        let longs = system_longs(&m);
        let [first, last, default, brk] = m.chars.ansi(face.code_page).ok_or_else(|| system_error(API, system::SystemError::Unmeasured))?;
        let bytes = wire::textmetrica_bytes(wire::longs(longs).ok_or(unsupported(API, Gdi32Case::TooWide))?, [first, last, default, brk, 0, 0, 0, m.pitch_and_family, m.charset]);
        // 登録したフォントの GetTextMetricsA は字の形を決めず、機械のフォントのものは決める (guest/textkeep.golden)。
        ctx.dll_mut().font_used(dc.0);
        return written_true(ctx, API, out.get(), &bytes);
    }
    if let Some(reply) = refuse_null_dc(ctx, dc.0)? {
        return Ok(reply);
    }
    if let Some(font) = raster_of(ctx.dll(), TextDc::new(ctx.dll(), API, dc.0)?) {
        let bytes = wire::textmetrica_bytes(wire::longs(font.longs).ok_or(unsupported(API, Gdi32Case::TooWide))?, font.tail);
        return written_true(ctx, API, out.get(), &bytes);
    }
    default_font(ctx.dll(), API, TextDc::new(ctx.dll(), API, dc.0)?)?;
    let bytes = wire::textmetrica_bytes(metrics::METRICS.map(u32::cast_signed), metrics::METRIC_BYTES);
    written_true(ctx, API, out.get(), &bytes)
}

/// 登録したフォントの TEXTMETRIC の 11 個の LONG と斜体のバイト ([`truetype::metrics`](super::text::truetype::metrics)、overhang 0、縦横比 96)。
///
/// # 契約
/// - 拒む: 大きさが決まらなければ `api` の FontSizeUndetermined
/// - 後: (LONG、斜体なら 255 で他は 0) @test(sake::guests gdifont::the_default_host_matches_windows) @test(sake::guests fontfilew_matches_japanese_windows)
///
/// 篩型で絞らない: フォントはどの値でも (寸法を引くだけ)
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
fn system_longs(m: &system::Metrics) -> [i64; 11] {
    [m.height, m.ascent, m.descent, m.internal, 0, m.average, m.maximum, m.weight, 0, 96, 96].map(i64::from)
}

/// GetTextMetricsW: TEXTMETRICW (Windows 実機 guest/fontfilew.ja-golden の metrics)。
///
/// # 契約
/// - 拒む: NULL でも DC でもないハンドル、登録したフォントでも機械のフォントでもないフォント (点の文字のファイルを添えていない既定のフォントも測っていない)、
///   OS/2 の無い登録したフォント、[`system::wide_chars`]・[`system::pitch_and_family`] の測っていない面と文字集合、
///   機械のフォントの [`system::metrics`] の拒むもの、書けない出力先なら `End`
/// - 後: NULL の DC は ERROR_INVALID_HANDLE で FALSE。他は TEXTMETRICW の 60 バイトを書いて TRUE: LONG は GetTextMetricsA と同じ
///   (登録したフォントの太さ 0 は OS/2 の usWeightClass)、文字は [`system::wide_chars`]、形は [`system::pitch_and_family`]
///   (機械のフォントは GetTextMetricsA と同じ)、文字集合は頼んだもの、padding は 0。点の文字のフォントは [`raster::Raster::wide_chars`] の文字。最後のエラーは変えない @test(sake::guests fontfilew_matches_japanese_windows) @test(sake::guests westfont::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 最後のエラーを書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdi>, (Hdc, Va)) -> Result<Reply, End>)]
fn get_text_metrics_w(ctx: &mut Ctx<'_, '_, Gdi>, (dc, out): (Hdc, Va)) -> Result<Reply, End> {
    const API: &str = "GetTextMetricsW";
    let unmeasured = || unsupported(API, Gdi32Case::UnmeasuredWideMetrics);
    if let Some(font) = measured_of(ctx, dc.0) {
        return written_true(ctx, API, out.get(), &crate::guest::le_bytes(&font.wide));
    }
    if let Some((ttf, logical)) = memfont_of(ctx.dll(), TextDc::new(ctx.dll(), API, dc.0)?) {
        let os2 = ttf.os2.ok_or_else(unmeasured)?;
        let (mut longs, italic) = memfont_longs(API, ttf, logical)?;
        if logical.weight() == 0 {
            longs[7] = i64::from(os2.weight);
        }
        let code_page = ctx.core().code_page;
        let chars = system::wide_chars(os2.char_range, logical.charset(), code_page).ok_or_else(unmeasured)?;
        let pitch = system::pitch_and_family(os2.panose, ttf.fixed_pitch, code_page).ok_or_else(unmeasured)?;
        let bytes = wire::textmetricw_bytes(wire::longs(longs).ok_or(unsupported(API, Gdi32Case::TooWide))?, chars, [italic, 0, 0, pitch, logical.charset()]);
        return written_true(ctx, API, out.get(), &bytes);
    }
    if let Some((face, logical)) = sysfont_of(ctx.dll(), TextDc::new(ctx.dll(), API, dc.0)?) {
        let code_page = ctx.core().code_page;
        let m = system::metrics(&ctx.dll().system, face, logical).map_err(|error| system_error(API, error))?;
        let longs = system_longs(&m);
        let chars = m.chars.wide(m.charset, code_page).ok_or_else(unmeasured)?;
        let bytes = wire::textmetricw_bytes(wire::longs(longs).ok_or(unsupported(API, Gdi32Case::TooWide))?, chars, [0, 0, 0, m.pitch_and_family, m.charset]);
        return written_true(ctx, API, out.get(), &bytes);
    }
    if let Some(reply) = refuse_null_dc(ctx, dc.0)? {
        return Ok(reply);
    }
    if let Some(font) = raster_of(ctx.dll(), TextDc::new(ctx.dll(), API, dc.0)?) {
        let [_, _, _, _, italic, underline, strike, pitch, charset] = font.tail;
        let chars = font.wide_chars(ctx.core().code_page).ok_or_else(unmeasured)?;
        let bytes = wire::textmetricw_bytes(wire::longs(font.longs).ok_or(unsupported(API, Gdi32Case::TooWide))?, chars, [italic, underline, strike, pitch, charset]);
        return written_true(ctx, API, out.get(), &bytes);
    }
    default_font(ctx.dll(), API, TextDc::new(ctx.dll(), API, dc.0)?)?;
    Err(unmeasured())
}

/// # 契約
/// - 拒む: NULL でも DC でもないハンドル、既定でもメモリのフォントでも機械のフォントでもないフォント、負の長さ、読めない文字列、制御文字 (0x00-0x1F・0x7F)、
///   機械のフォントの [`system_codes`] の拒む文字と文字の間隔 (測っていない)、書けない出力先なら `End`
/// - 後: 機械のフォントは各々の文字の [`system::advance`] の和と、空でなければ em の画素の数 (Windows 実機 guest/sysfont.golden の letters・guest/textstrike.golden)。
///   NULL の DC は ERROR_INVALID_HANDLEで FALSE。他は文字列の幅 (ASCII の幅の表の和。cp932 の lead byte と続くバイトの対は一律 16、0x80-0xFF の単バイトは測った表。文字の間隔が 0 でなければ文字ごとに間隔を足す) と高さ (空でなければ 18、空なら 0) を SIZE に書いて TRUE。長さは `len` の文字まで。空でない文字列なら最後のエラーを 0 にする @test(sake::guests gditext::the_default_host_matches_windows) @test(sake::guests westfont::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 最後のエラーを書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdi>, (Hdc, Va, DataLength, Va)) -> Result<Reply, End>)]
fn get_text_extent_point32_a(ctx: &mut Ctx<'_, '_, Gdi>, (dc, text, len, out): (Hdc, Va, DataLength, Va)) -> Result<Reply, End> {
    const API: &str = "GetTextExtentPoint32A";
    if dc.0 == 0 {
        return ctx.fail(WinError::INVALID_HANDLE, 0);
    }
    let bytes = read_text(ctx, API, text.get(), len.0)?;
    if !bytes.is_empty() {
        ctx.dll_mut().text_used(dc.0, smooth::bytes_trace(&bytes));
    }
    let (width, height) = text_extent(ctx.dll(), API, dc.0, &bytes)?;
    let height = if len.0 == 0 { 0 } else { height };
    abi::write_bytes(ctx.core().process, ctx.env(), out, &wire::size_bytes(width, height)).or_unsupported(API, Gdi32Case::UnwritableOut)?;
    if !bytes.is_empty() {
        ctx.set_last_error(WinError::SUCCESS)?;
    }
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
pub(in crate::win) fn text_extent(gdi: &Gdi, api: &'static str, dc: u32, bytes: &[u8]) -> Result<(i32, i32), End> {
    let too_wide = |_| unsupported(api, Gdi32Case::TooWide);
    if let Some((ttf, logical)) = memfont_of(gdi, TextDc::new(gdi, api, dc)?) {
        let extra = i64::from(dc_ref_of(gdi, api, dc)?.attributes.extra);
        let width = if bytes.is_empty() { 0 } else {
            metrics::measure_memfont(ttf, logical, bytes, extra, false).map_err(|error| memfont_error(api, error))?.width
        };
        let measured = super::text::truetype::metrics(ttf, logical).ok_or(unsupported(api, Gdi32Case::FontSizeUndetermined))?;
        let height = measured.first().copied().unwrap_or(0);
        return Ok((i32::try_from(width).map_err(too_wide)?, i32::try_from(height).map_err(too_wide)?));
    }
    if let Some((face, logical)) = sysfont_of(gdi, TextDc::new(gdi, api, dc)?) {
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
    let extra = dc_ref_of(gdi, api, dc)?.attributes.extra;
    if let Some(font) = raster_of(gdi, TextDc::new(gdi, api, dc)?) {
        let ends = raster_ends(font, api, bytes, extra)?;
        let [height, ..] = font.longs;
        return Ok((ends.last().copied().map_or(Ok(0), i32::try_from).map_err(too_wide)?, i32::try_from(height).map_err(too_wide)?));
    }
    default_font(gdi, api, TextDc::new(gdi, api, dc)?)?;
    let (width, chars) = if bytes.is_empty() { (0, 0) } else {
        let measured = metrics::measure_system(bytes, false).ok_or(unsupported(api, Gdi32Case::ControlCharacter))?;
        (measured.width, measured.chars)
    };
    let spaced = width.wrapping_add(u32::from_le_bytes(extra.to_le_bytes()).wrapping_mul(chars));
    Ok((spaced.cast_signed(), metrics::HEIGHT.cast_signed()))
}

/// 点の文字のフォントで並べた文字列の、バイトごとの終わりの位置 (2 バイトの字は両方のバイトに同じ値)。
///
/// # 契約
/// - 拒む: 位置が溢れれば `TooWide`、[`raster::Raster::steps`] の拒む字なら、その場合
/// - 後: 字ごとの [`draw::laid::spaced`] の進みの和 @test(sake::guests stockfont::the_default_host_matches_windows) @test(sake::guests stockfont_matches_japanese_windows)
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: 切れ端はどの長さでも (足すだけ)
fn raster_ends(font: &raster::Raster, api: &'static str, text: &[u8], extra: i32) -> Result<Vec<i64>, End> {
    let mut ends = Vec::with_capacity(text.len());
    let mut end = 0i64;
    for (step, bytes) in font.steps(text, extra != 0).map_err(|case| unsupported(api, case))? {
        end = end.checked_add(draw::spaced(step, i64::from(extra))).ok_or(unsupported(api, Gdi32Case::TooWide))?;
        ends.extend(core::iter::repeat_n(end, bytes));
    }
    Ok(ends)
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

/// # 契約
/// - 拒む: NULL でも DC でもないハンドル、既定でないフォント、負の長さ、読めない文字列、制御文字、書けない出力先なら `End`
/// - 後: NULL の DC は ERROR_INVALID_HANDLE で FALSE。fit が NULL でなければ最大の幅に収まるバイト数を `fit` に、各バイトまでの累積の幅 (2 バイト文字は両バイトに同じ値) を収まる分だけ `partial` に。fit が NULL なら最大の幅は無視する。文字列全体の幅と高さを `size` に書いて TRUE。fit と partial は NULL でもよい。size が NULL なら FALSE。1252 の SYSTEM_FONT は、負の最大の幅を限りの無い幅と読む。空でない文字列なら最後のエラーを 0 にする @test(sake::guests gditext::the_default_host_matches_windows) @test(sake::guests westfont::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 最後のエラーを書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdi>, (Hdc, Va, DataLength, Extent, Va, Va, Va)) -> Result<Reply, End>)]
fn get_text_extent_ex_point_a(ctx: &mut Ctx<'_, '_, Gdi>, (dc, text, len, maxwidth, fit, partial, size): (Hdc, Va, DataLength, Extent, Va, Va, Va)) -> Result<Reply, End> {
    const API: &str = "GetTextExtentExPointA";
    if dc.0 == 0 {
        return ctx.fail(WinError::INVALID_HANDLE, 0);
    }
    let raster = raster_of(ctx.dll(), TextDc::new(ctx.dll(), API, dc.0)?).is_some();
    if !raster && memfont_of(ctx.dll(), TextDc::new(ctx.dll(), API, dc.0)?).is_none() {
        default_font(ctx.dll(), API, TextDc::new(ctx.dll(), API, dc.0)?)?;
    }
    if size.get() == 0 {
        return ctx.fail(WinError::INVALID_PARAMETER, 0);
    }
    let text = read_text(ctx, API, text.get(), len.0)?;
    if !text.is_empty() {
        ctx.dll_mut().text_used(dc.0, smooth::bytes_trace(&text));
    }
    let endless = maxwidth.0 < 0 && raster_of(ctx.dll(), TextDc::new(ctx.dll(), API, dc.0)?).is_some_and(raster::Raster::is_western_system);
    let cumulative = fit.get() != 0 || partial.get() != 0;
    let (total, height, widths) = if let Some((ttf, logical)) = memfont_of(ctx.dll(), TextDc::new(ctx.dll(), API, dc.0)?) {
        let extra = i64::from(dc_ref_of(ctx.dll(), API, dc.0)?.attributes.extra);
        let measured = metrics::measure_memfont(ttf, logical, &text, extra, cumulative).map_err(|error| memfont_error(API, error))?;
        let m = super::text::truetype::metrics(ttf, logical).ok_or(unsupported(API, Gdi32Case::FontSizeUndetermined))?;
        (measured.width, m.first().copied().unwrap_or(0), measured.cumulative_by_byte)
    } else if let Some(font) = raster_of(ctx.dll(), TextDc::new(ctx.dll(), API, dc.0)?) {
        let ends = raster_ends(font, API, &text, dc_ref_of(ctx.dll(), API, dc.0)?.attributes.extra)?;
        let [height, ..] = font.longs;
        (ends.last().copied().unwrap_or(0), height, ends)
    } else {
        let measured = metrics::measure_system(&text, cumulative).ok_or(unsupported(API, Gdi32Case::ControlCharacter))?;
        (i64::from(measured.width.cast_signed()), i64::from(metrics::HEIGHT), measured.cumulative_by_byte)
    };
    let fitted = if fit.get() == 0 || endless {
        len.0
    } else {
        u32::try_from(extents::fitting(&widths, maxwidth.0)).map_err(|_| unsupported(API, Gdi32Case::TooWide))?
    };
    if fit.get() != 0 && abi::write_bytes(ctx.core().process, ctx.env(), fit, &fitted.to_le_bytes()).or_none()?.is_none() {
        return Err(unsupported(API, Gdi32Case::UnwritableOut));
    }
    if partial.get() != 0 {
        let mut bytes = Vec::new();
        for value in widths.iter().take(crate::guest::host_len(fitted)) {
            bytes.extend_from_slice(&i32::try_from(*value).map_err(|_| unsupported(API, Gdi32Case::TooWide))?.to_le_bytes());
        }
        abi::write_bytes(ctx.core().process, ctx.env(), partial, &bytes).or_unsupported(API, Gdi32Case::UnwritableOut)?;
    }
    let long = |value: i64| i32::try_from(value).map_err(|_| unsupported(API, Gdi32Case::TooWide));
    let size_bytes = wire::size_bytes(long(total)?, if len.0 == 0 { 0 } else { long(height)? });
    abi::write_bytes(ctx.core().process, ctx.env(), size, &size_bytes).or_unsupported(API, Gdi32Case::UnwritableOut)?;
    if !text.is_empty() {
        ctx.set_last_error(WinError::SUCCESS)?;
    }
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
#[flux_rs::spec(fn(&mut Ctx<Gdi>, (Hdc, DataLength, Va)) -> Result<Reply, End>)]
fn get_text_face_a(ctx: &mut Ctx<'_, '_, Gdi>, (dc, size, out): (Hdc, DataLength, Va)) -> Result<Reply, End> {
    const API: &str = "GetTextFaceA";
    const SYSTEM: &[u8] = b"System";
    if dc.0 == 0 {
        return ctx.fail(WinError::INVALID_HANDLE, 0);
    }
    // メモリのフォントは、登録したフォントの族の名前 (Windows 実機 guest/dialog.golden の probe.face)。
    let face = if let Some((ttf, _)) = memfont_of(ctx.dll(), TextDc::new(ctx.dll(), API, dc.0)?) {
        ascii_face(&ttf.family).ok_or(unsupported(API, Gdi32Case::NonAsciiCharacter))?
    } else if let Some((face, logical)) = sysfont_of(ctx.dll(), TextDc::new(ctx.dll(), API, dc.0)?) {
        system::text_face(&ctx.dll().system, face, logical).map_err(|error| system_error(API, error))?
    } else if let Some(font) = raster_of(ctx.dll(), TextDc::new(ctx.dll(), API, dc.0)?) {
        font.face.clone()
    } else {
        default_font(ctx.dll(), API, TextDc::new(ctx.dll(), API, dc.0)?)?;
        SYSTEM.to_vec()
    };
    let face = face.as_slice();
    if size.0 == 0 {
        return Err(unsupported(API, Gdi32Case::ZeroSize));
    }
    let room = usize::clamped(size.0).saturating_sub(1);
    let shown = room.min(face.len());
    let mut bytes = Vec::with_capacity(shown.saturating_add(1));
    bytes.extend_from_slice(face.get(..shown).unwrap_or(&[]));
    bytes.push(0);
    abi::write_bytes(ctx.core().process, ctx.env(), out, &bytes).or_unsupported(API, Gdi32Case::UnwritableOut)?;
    Ok(Reply::Return(u32::clamped(shown)))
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
#[flux_rs::spec(fn(&mut Ctx<Gdi>, (Hdc, Number, Number, Va, DataLength, Va, Va)) -> Result<Reply, End>)]
fn get_glyph_outline_a(ctx: &mut Ctx<'_, '_, Gdi>, (dc, ch, format, gm, size, buf, matrix): (Hdc, Number, Number, Va, DataLength, Va, Va)) -> Result<Reply, End> {
    const API: &str = "GetGlyphOutlineA";
    ctx.dll_mut().font_used(dc.0);
    let Some((font, logical)) = memfont_of(ctx.dll(), TextDc::new(ctx.dll(), API, dc.0)?) else {
        let code_page = ctx.core().code_page;
        let charset = match sysfont_of(ctx.dll(), TextDc::new(ctx.dll(), API, dc.0)?) {
            Some((face, logical)) => system::charset(logical.charset(), face.code_page).ok_or(unsupported(API, Gdi32Case::UnmeasuredSystemFont))?,
            None => system::dialog_charset(code_page),
        };
        let Some(code) = system::Spelled::of(ch.0, charset).code(charset) else {
            return ctx.fail(WinError::INVALID_PARAMETER, 0);
        };
        return glyphform::answered(ctx, API, code, glyphform::Asked { dc: dc.0, format: format.0, metrics: gm.get(), size: size.0, buffer: buf.get(), matrix: matrix.get() });
    };
    if format.0 != 1 {
        return Err(unsupported(API, Gdi32Case::OtherGlyphFormat));
    }
    if ch.0 > 0xFF {
        return Err(unsupported(API, Gdi32Case::NonAsciiCharacter));
    }
    let Some(outline) = super::text::truetype::glyph_outline(font, logical, ch.0) else {
        return Err(unsupported(API, Gdi32Case::GlyphNotScanConvertible));
    };
    let super::text::truetype::Outline { need, bx, by, ox, oy, inc, bits } = outline;
    let need = u32::try_from(need).map_err(|_| unsupported(API, Gdi32Case::TooWide))?;
    let gmb = wire::glyphmetrics_bytes((bx, by), (ox, oy), inc).ok_or(unsupported(API, Gdi32Case::TooWide))?;
    if gm.get() != 0 && abi::write_bytes(ctx.core().process, ctx.env(), gm, &gmb).or_none()?.is_none() {
        return Err(unsupported(API, Gdi32Case::UnwritableGlyphMetrics));
    }
    if buf.get() != 0 && size.0 >= need && !bits.is_empty() && abi::write_bytes(ctx.core().process, ctx.env(), buf, &bits).or_none()?.is_none() {
        return Err(unsupported(API, Gdi32Case::UnwritableBitmap));
    }
    ctx.fail(WinError::SUCCESS, need)
}
