//! フォントのファイルの表をそのまま答える関数: GetFontData・GetFontUnicodeRanges・GetGlyphIndicesW・GetKerningPairsA/W・GetTextCharset・GetTextCharsetInfo・GetTextFaceW。
//!
//! 規則は CI の Windows で、メモリのフォントと MS ゴシックの三つの面を測った (guest/texttable.golden、docs/measured/gdi32.md)。

use crate::text::TextDc;
use sake::guest::Va;
use sake::win::args::{DataLength, Flags, Hdc, Number, Offset};
use super::extents::read_units;
use super::font::{Bound, Font};
use super::sysface::{Face, FontFile};
use super::system::{self, SystemFace};
use super::ttf::{self, Reader, Ttf, tables_at};
use super::widths::is_no_dc;
use super::{default_font, is_stock, own_face_of, system_error, written_true};
use sake::end::End;
use sake::run::CodePage;
use sake::win::Reply;
use sake::win::api::{Api, api, unsupported};
use crate::cases::Gdi32Case;
use sake::win::ctx::Ctx;
use sake::win::error::WinError;
use crate::{Gdi, Hgdi, Life, Object};
use sake::win::kernel32::codepage::wide;

/// フォントの表の関数。
pub static APIS: [Api; 8] = [
    api!(Gdi32, "GetFontData", get_font_data),
    api!(Gdi32, "GetFontUnicodeRanges", get_font_unicode_ranges),
    api!(Gdi32, "GetGlyphIndicesW", get_glyph_indices_w),
    api!(Gdi32, "GetKerningPairsA", get_kerning_pairs_a),
    api!(Gdi32, "GetKerningPairsW", get_kerning_pairs_w),
    api!(Gdi32, "GetTextCharset", get_text_charset),
    api!(Gdi32, "GetTextCharsetInfo", get_text_charset_info),
    api!(Gdi32, "GetTextFaceW", get_text_face_w),
];

/// GetFontData と GetGlyphIndicesW の失敗の答え (GDI_ERROR)。
const GDI_ERROR: u32 = u32::MAX;
/// GetTextCharset の、DC でないハンドルの答え (DEFAULT_CHARSET)。
const DEFAULT_CHARSET: u32 = 1;
/// 面に無い字に 0xFFFF を答えさせる GetGlyphIndicesW の旗。
const GGI_MARK_NONEXISTING_GLYPHS: u32 = 1;
/// OS/2 の ulUnicodeRange1 から 4 の位置。
const UNICODE_RANGES: [usize; 4] = [42, 46, 50, 54];
/// OS/2 の ulCodePageRange1・2 の位置。
const CODE_PAGE_RANGES: [usize; 2] = [78, 82];

/// 表を読むフォント。
pub(super) enum Source<'a> {
    /// メモリかファイルから登録したフォント。
    Registered(&'a Ttf, &'a [u8], &'a Font),
    /// 機械のフォントの面。
    Machine(&'a FontFile, &'a Face, SystemFace, &'a Font),
}

impl Source<'_> {
    /// ファイルの中身と、面の目録の位置。
    ///
    /// # 契約
    /// - 後: 登録したフォントは 0、TTC の面はその目録の位置 @test(sake::guests texttable::the_default_host_matches_windows)
    fn file(&self) -> (&[u8], usize) {
        match self {
            Source::Registered(_, bytes, _) => (bytes, 0),
            Source::Machine(file, face, ..) => (&file.bytes, face.directory),
        }
    }

    /// タグ `tag` の表。
    ///
    /// # 契約
    /// - 拒む: 無い表は `None`
    /// - 後: 表の中身 @test(sake::guests texttable::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: タグはどの値でも (比べるだけ)
    pub(super) fn table(&self, tag: [u8; 4]) -> Option<Reader<'_>> {
        let (bytes, directory) = self.file();
        tables_at(bytes, directory)?.get(tag)
    }
}

/// `dc` に選んだフォントの表。
///
/// # 契約
/// - 拒む: DC でないハンドル、SYSTEM_FONT と MS Shell Dlg 2 と名前の結べないフォントなら `End`
/// - 後: フォントの中身と論理フォント @test(sake::guests texttable::the_default_host_matches_windows)
///
/// 篩型で絞らない: 番号はどの値でも (表を引くだけ)
pub(super) fn source<'a>(ctx: &'a Ctx<'_, '_, Gdi>, api: &'static str, dc: u32) -> Result<Source<'a>, End> {
    source_of(ctx.dll(), api, dc)
}

/// [`source`] の、gdi32 の状態だけから引く形。
///
/// # 契約
/// - 拒む: [`source`] の拒むもの
/// - 後: フォントの中身と論理フォント @test(sake::guests texttable::the_default_host_matches_windows) @test(sake::guests uspjoin::the_default_host_matches_windows)
///
/// 篩型で絞らない: 番号はどの値でも (表を引くだけ)
fn source_of<'a>(gdi: &'a Gdi, api: &'static str, dc: u32) -> Result<Source<'a>, End> {
    if let Some((face, logical)) = own_face_of(gdi, api, TextDc::new(gdi, api, dc)?)? {
        let file = gdi.system.get(face.file).ok_or(sake::win::state("機械のフォントのファイルが無い"))?;
        let found = file.faces.get(face.face).ok_or(sake::win::state("機械のフォントの面が無い"))?;
        return Ok(Source::Machine(file, found, face, logical));
    }
    if let Some(Object::Font(logical, Life::Live)) = gdi.dc_ref(Hgdi(dc)).and_then(|state| gdi.get(state.font.handle()))
        && let Bound::Memory(id) = logical.bound
        && let Some(registered) = gdi.registration(id)
    {
        return Ok(Source::Registered(&registered.ttf, &registered.bytes, logical));
    }
    default_font(gdi, api, TextDc::new(gdi, api, dc)?)?;
    Err(unsupported(api, Gdi32Case::NonDefaultFont))
}

/// 書体が字形を置き換えると言う (GSUB の表に札のある) 文字の種類。
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Reshaped {
    /// OS/2 の表の無い書体。札を見ない。
    Every,
    /// GSUB の ScriptList の札。
    Listed(Vec<u32>),
}

/// GSUB の表 `table` の ScriptList の札。
///
/// # 契約
/// - 後: 表の終わりの前まで、並びの順の札 @test(the_gothic_faces_reshape_three_scripts)
///
/// 篩型で絞らない: 表の中身はどの値でも (読める所まで読む)
fn script_tags(table: &Reader<'_>) -> Vec<u32> {
    let mut tags = Vec::new();
    let Some(list) = table.u16(4).map(usize::from) else { return tags };
    let Some(count) = table.u16(list) else { return tags };
    let mut at = list.saturating_add(2);
    for _ in 0..count {
        let Some(tag) = table.u32(at) else { return tags };
        tags.push(tag);
        at = at.saturating_add(6);
    }
    tags
}

impl Gdi {
    /// DC `dc` に選んだフォントが字形を置き換えると言う、文字の種類。
    ///
    /// # 契約
    /// - 拒む: DC でないハンドルと、表を引けないフォントなら `End`
    /// - 後: OS/2 の表が無ければ [`Reshaped::Every`]、他は GSUB の札 (表が無ければ空) @test(sake::guests uspjoin::the_default_host_matches_windows)
    /// - 失敗: 何も変えない
    ///
    /// 篩型で絞らない: ハンドルはどの値でも (表を引くだけ)
    pub fn reshaped(&self, api: &'static str, dc: Hdc) -> Result<Reshaped, End> {
        let found = source_of(self, api, dc.0)?;
        if found.table(*b"OS/2").is_none() {
            return Ok(Reshaped::Every);
        }
        let tags = match found.table(*b"GSUB") {
            Some(table) => script_tags(&table),
            None => Vec::new(),
        };
        Ok(Reshaped::Listed(tags))
    }
}

/// 長さ `len` の表の、`offset` からの `size` バイト (`whole` なら残りの全部) の数。
///
/// # 契約
/// - 拒む: 表の終わりを過ぎる位置なら `None`
/// - 後: 残りと頼んだ長さの小さい方 @kani(gdi_font_data_share) @test(sake::guests texttable::the_default_host_matches_windows)
///
/// 篩型で絞らない: 長さはどの値でも (比べるだけ)
fn share(len: usize, offset: usize, size: usize, whole: bool) -> Option<usize> {
    let rest = len.checked_sub(offset)?;
    Some(if whole { rest } else { rest.min(size) })
}

/// GetFontData: フォントのファイルの表のバイト列。
///
/// # 契約
/// - 拒む: [`source`] の拒むもの、書けない出力先なら `End`
/// - 後: DC でないハンドルは ERROR_INVALID_HANDLE で GDI_ERROR。表 0 は面の目録からファイルの終わりまで、表 ttcf は TTC のファイルの全体。無い表と、表の終わりを過ぎる位置は (最後のエラーを変えずに) GDI_ERROR。
///   出力先が NULL か大きさ 0 なら `offset` からの残りの長さ、他は残りと大きさの小さい方を写して、写した長さ @test(sake::guests texttable::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdi>, (Hdc, Number, Offset, Va, DataLength)) -> Result<Reply, End>)]
fn get_font_data(ctx: &mut Ctx<'_, '_, Gdi>, (dc, table, offset, out, size): (Hdc, Number, Offset, Va, DataLength)) -> Result<Reply, End> {
    const API: &str = "GetFontData";
    ctx.dll_mut().font_used(dc.0);
    if is_no_dc(ctx.dll(), dc.0) {
        return ctx.fail(WinError::INVALID_HANDLE, GDI_ERROR);
    }
    let found = source(ctx, API, dc.0)?;
    let (file, directory) = found.file();
    let bytes = match table.0.to_le_bytes() {
        [0, 0, 0, 0] => file.get(directory..),
        [b't', b't', b'c', b'f'] => file.starts_with(b"ttcf").then_some(file),
        tag => found.table(tag).map(|table| table.bytes),
    };
    let whole = out.get() == 0 || size.0 == 0;
    let offset = sake::guest::host_len(offset.0);
    let Some((bytes, count)) = bytes.and_then(|bytes| Some((bytes, share(bytes.len(), offset, sake::guest::host_len(size.0), whole)?))) else {
        return Ok(Reply::Return(GDI_ERROR));
    };
    if !whole {
        let part = bytes.get(offset..).and_then(|rest| rest.get(..count)).unwrap_or_default().to_vec();
        written_true(ctx, API, out.get(), &part)?;
    }
    Ok(Reply::Return(u32::try_from(count).map_err(|_| unsupported(API, Gdi32Case::TooWide))?))
}

/// 字の範囲 `runs` (初めの字と数) の GLYPHSET の前の 4 語。
///
/// # 契約
/// - 拒む: 長さか字の数が 32 ビットに収まらなければ `None`
/// - 後: 長さ (16 バイトと、範囲ごとに 4 バイト)、旗 0、字の数の和、範囲の数 @kani(gdi_glyph_set) @test(sake::guests texttable::the_default_host_matches_windows)
///
/// 篩型で絞らない: 範囲はどの値でも (溢れは断る)
fn glyph_set(runs: &[(u16, u16)]) -> Option<[u32; 4]> {
    let count = u32::try_from(runs.len()).ok()?;
    let size = count.checked_mul(4)?.checked_add(16)?;
    let mut glyphs = 0u32;
    for (_, many) in runs {
        glyphs = glyphs.checked_add(u32::from(*many))?;
    }
    Some([size, 0, glyphs, count])
}

/// GetFontUnicodeRanges: 面にある字の範囲 (GLYPHSET)。
///
/// # 契約
/// - 拒む: [`source`]・[`ttf::segments`] の拒むもの、書けない出力先なら `End`
/// - 後: DC でないハンドルは最後のエラーを変えずに 0。他は GLYPHSET (長さ、旗 0、字の数、範囲の数、文字対応表の区間ごとの初めの字と数) を、出力先が NULL でなければ書いて、その長さ @test(sake::guests texttable::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdi>, (Hdc, Va)) -> Result<Reply, End>)]
fn get_font_unicode_ranges(ctx: &mut Ctx<'_, '_, Gdi>, (dc, out): (Hdc, Va)) -> Result<Reply, End> {
    const API: &str = "GetFontUnicodeRanges";
    ctx.dll_mut().font_used(dc.0);
    if is_no_dc(ctx.dll(), dc.0) {
        return Ok(Reply::Return(0));
    }
    let runs = source(ctx, API, dc.0)?.table(*b"cmap").and_then(ttf::segments).ok_or(unsupported(API, Gdi32Case::UnmeasuredFontFacts))?;
    let head = glyph_set(&runs).ok_or(unsupported(API, Gdi32Case::TooWide))?;
    let [size, ..] = head;
    if out.get() != 0 {
        let mut bytes = Vec::new();
        for word in head {
            bytes.extend_from_slice(&word.to_le_bytes());
        }
        for (first, count) in runs {
            bytes.extend_from_slice(&first.to_le_bytes());
            bytes.extend_from_slice(&count.to_le_bytes());
        }
        written_true(ctx, API, out.get(), &bytes)?;
    }
    Ok(Reply::Return(size))
}

/// 字のグリフの番号 `glyph` (面に無ければ 0) の、旗 `flags` での答え。
///
/// # 契約
/// - 後: 面に無い字は GGI_MARK_NONEXISTING_GLYPHS なら 0xFFFF、他は番号のまま @kani(gdi_told_glyph) @test(sake::guests texttable::the_default_host_matches_windows)
///
/// 篩型で絞らない: 番号と旗はどの値でも (写すだけ)
const fn told_glyph(glyph: u16, flags: u32) -> u16 {
    if glyph == 0 && flags & GGI_MARK_NONEXISTING_GLYPHS != 0 { u16::MAX } else { glyph }
}

/// GetGlyphIndicesW: 字ごとのグリフの番号。
///
/// # 契約
/// - 拒む: [`source`]・[`read_units`] の拒むもの、書けない出力先なら `End`
/// - 後: DC でないハンドル、NULL の文字列か出力先、0 個は、最後のエラーを変えずに GDI_ERROR。他は番号 (面に無い字は 0、GGI_MARK_NONEXISTING_GLYPHS なら 0xFFFF) を書いて、字の数 @test(sake::guests texttable::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdi>, (Hdc, Va, DataLength, Va, Flags)) -> Result<Reply, End>)]
fn get_glyph_indices_w(ctx: &mut Ctx<'_, '_, Gdi>, (dc, text, len, out, flags): (Hdc, Va, DataLength, Va, Flags)) -> Result<Reply, End> {
    const API: &str = "GetGlyphIndicesW";
    ctx.dll_mut().font_used(dc.0);
    if is_no_dc(ctx.dll(), dc.0) || text.get() == 0 || out.get() == 0 || len.0 == 0 {
        return Ok(Reply::Return(GDI_ERROR));
    }
    let units = read_units(ctx, API, text.get(), len.0)?;
    let found = source(ctx, API, dc.0)?;
    let mut bytes = Vec::with_capacity(units.len().saturating_mul(2));
    for unit in units {
        let glyph = match &found {
            Source::Registered(ttf, ..) => ttf::glyph_of(ttf, u32::from(unit)),
            Source::Machine(_, face, ..) => face.cmap.binary_search_by_key(&u32::from(unit), |(code, _)| *code).ok().and_then(|at| face.cmap.get(at)).map_or(0, |(_, glyph)| *glyph),
        };
        bytes.extend_from_slice(&told_glyph(glyph, flags.0).to_le_bytes());
    }
    written_true(ctx, API, out.get(), &bytes)?;
    Ok(Reply::Return(len.0))
}

/// 詰める字の組の出力先 `out` が、NULL でないのに置ける数 `count` が 0 か。
///
/// # 契約
/// - 後: 出力先があって 0 個のときだけ真 @kani(gdi_kerning_room) @test(sake::guests texttable::the_default_host_matches_windows)
///
/// 篩型で絞らない: 数と番地はどの値でも (比べるだけ)
const fn roomless(count: u32, out: u32) -> bool {
    count == 0 && out != 0
}

/// 詰める字の組の数を答える二つの関数。
///
/// # 契約
/// - 拒む: [`source`] の拒むもの、詰め幅の表 (kern) のあるフォントなら `End`
/// - 後: 0 個の出力先が NULL でなければ ERROR_INVALID_PARAMETER で 0。DC でないハンドルと表の無いフォントは、最後のエラーを変えずに 0 @test(sake::guests texttable::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 最後のエラーを書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdi>, &str, (Hdc, DataLength, Va)) -> Result<Reply, End>)]
fn kerning(ctx: &mut Ctx<'_, '_, Gdi>, api: &'static str, (dc, count, out): (Hdc, DataLength, Va)) -> Result<Reply, End> {
    ctx.dll_mut().font_used(dc.0);
    if roomless(count.0, out.get()) {
        return ctx.fail(WinError::INVALID_PARAMETER, 0);
    }
    if !is_no_dc(ctx.dll(), dc.0) && source(ctx, api, dc.0)?.table(*b"kern").is_some() {
        return Err(unsupported(api, Gdi32Case::UnmeasuredFontFacts));
    }
    Ok(Reply::Return(0))
}

/// GetKerningPairsA: 詰める字の組。
///
/// # 契約
/// - 拒む: [`kerning`] の拒むもの
/// - 後: [`kerning`] の答え @test(sake::guests texttable::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — [`kerning`] に従う
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdi>, (Hdc, DataLength, Va)) -> Result<Reply, End>)]
fn get_kerning_pairs_a(ctx: &mut Ctx<'_, '_, Gdi>, arguments: (Hdc, DataLength, Va)) -> Result<Reply, End> {
    kerning(ctx, "GetKerningPairsA", arguments)
}

/// GetKerningPairsW: 詰める字の組。
///
/// # 契約
/// - 拒む: [`kerning`] の拒むもの
/// - 後: [`kerning`] の答え @test(sake::guests texttable::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — [`kerning`] に従う
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdi>, (Hdc, DataLength, Va)) -> Result<Reply, End>)]
fn get_kerning_pairs_w(ctx: &mut Ctx<'_, '_, Gdi>, arguments: (Hdc, DataLength, Va)) -> Result<Reply, End> {
    kerning(ctx, "GetKerningPairsW", arguments)
}

/// OS/2 の表 `os2` の、字の範囲とコードページの印。
///
/// # 契約
/// - 拒む: 版 0 (コードページの印が無い) か、短い表なら `None`
/// - 後: ulUnicodeRange1 から 4 と ulCodePageRange1・2 の順の六つの語 @kani(gdi_font_signature) @test(sake::guests texttable::the_default_host_matches_windows)
///
/// 篩型で絞らない: 引数は表だけ
fn signature(os2: &Reader<'_>) -> Option<[u32; 6]> {
    if os2.u16(0)? == 0 {
        return None;
    }
    let [first, second, third, fourth] = UNICODE_RANGES;
    let [low, high] = CODE_PAGE_RANGES;
    Some([os2.u32(first)?, os2.u32(second)?, os2.u32(third)?, os2.u32(fourth)?, os2.u32(low)?, os2.u32(high)?])
}

/// `dc` のフォントの文字集合と、その印 (OS/2 の ulUnicodeRange1 から 4 と ulCodePageRange1・2)。
///
/// # 契約
/// - 拒む: [`source`] の拒むもの、頼んだ文字集合が 0 と 128 の他の登録したフォント、面の文字集合の決まらない機械のフォント、版 0 の OS/2 なら `End`
/// - 後: (文字集合、六つの語)。1252 の SYSTEM_FONT は 0 と 0 の印 @test(sake::guests texttable::the_default_host_matches_windows) @test(sake::guests westfont::the_default_host_matches_windows)
///
/// 篩型で絞らない: 番号はどの値でも (表を引くだけ)
fn charset_facts(ctx: &Ctx<'_, '_, Gdi>, api: &'static str, dc: u32) -> Result<(u32, [u32; 6]), End> {
    let unmeasured = || unsupported(api, Gdi32Case::UnmeasuredFontFacts);
    if is_stock(ctx.dll(), TextDc::new(ctx.dll(), api, dc)?) && ctx.core().code_page == CodePage::Western {
        return Ok((0, [0; 6]));
    }
    let found = source(ctx, api, dc)?;
    let charset = match &found {
        Source::Registered(_, _, logical) => Some(logical.charset()).filter(|charset| matches!(*charset, 0 | system::SHIFTJIS_CHARSET)),
        Source::Machine(_, _, face, logical) => system::charset(logical.charset(), face.code_page),
    };
    let words = found.table(*b"OS/2").and_then(|os2| signature(&os2)).ok_or_else(unmeasured)?;
    Ok((u32::from(charset.ok_or_else(unmeasured)?), words))
}

/// GetTextCharset: フォントの文字集合。
///
/// # 契約
/// - 拒む: [`charset_facts`] の拒むもの
/// - 後: DC でないハンドルは DEFAULT_CHARSET、他は文字集合。最後のエラーは変えない @test(sake::guests texttable::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — [`charset_answered`] に従う
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdi>, (Hdc,)) -> Result<Reply, End>)]
fn get_text_charset(ctx: &mut Ctx<'_, '_, Gdi>, (dc,): (Hdc,)) -> Result<Reply, End> {
    charset_answered(ctx, "GetTextCharset", dc, Va::new(0))
}

/// フォントの文字集合を答えて、印を `out` へ書く (NULL なら書かない)。
///
/// # 契約
/// - 拒む: [`charset_facts`] の拒むもの、書けない出力先なら `End`
/// - 後: DC でないハンドルは DEFAULT_CHARSET と 0 の印、他は文字集合と印。最後のエラーは変えない @test(sake::guests texttable::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
fn charset_answered(ctx: &mut Ctx<'_, '_, Gdi>, api: &'static str, dc: Hdc, out: Va) -> Result<Reply, End> {
    let (charset, words) = if is_no_dc(ctx.dll(), dc.0) { (DEFAULT_CHARSET, [0; 6]) } else { charset_facts(ctx, api, dc.0)? };
    if out.get() != 0 {
        written_true(ctx, api, out.get(), &sake::guest::le_bytes(&words))?;
    }
    Ok(Reply::Return(charset))
}

/// GetTextCharsetInfo: フォントの文字集合と、その印 (FONTSIGNATURE)。
///
/// # 契約
/// - 拒む: [`charset_facts`] の拒むもの、書けない出力先なら `End`
/// - 後: DC でないハンドルは DEFAULT_CHARSET と 0 の印、他は文字集合と印。印は出力先が NULL でなければ書く。旗は見ず、最後のエラーは変えない @test(sake::guests texttable::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdi>, (Hdc, Va, Flags)) -> Result<Reply, End>)]
fn get_text_charset_info(ctx: &mut Ctx<'_, '_, Gdi>, (dc, out, _flags): (Hdc, Va, Flags)) -> Result<Reply, End> {
    ctx.dll_mut().font_used(dc.0);
    charset_answered(ctx, "GetTextCharsetInfo", dc, out)
}

/// 名前 `name` を、置ける単位の数 `room` (出力先が無ければ `None`) に収めて NUL で終える。
///
/// # 契約
/// - 後: `room` より 1 少ない単位までの名前と NUL。`None` なら切らない @kani(gdi_face_name_ended) @test(sake::guests texttable::the_default_host_matches_windows)
/// - 変える: name
///
/// 篩型で絞らない: 数はどの値でも (収まるだけ残す)
#[flux_rs::spec(fn(&mut Vec<u16>, Option<usize>))]
fn end_name(name: &mut Vec<u16>, room: Option<usize>) {
    if let Some(room) = room {
        name.truncate(room.saturating_sub(1));
    }
    name.push(0);
}

/// GetTextFaceW: フォントの名前 (UTF-16)。
///
/// # 契約
/// - 拒む: SYSTEM_FONT の他の [`source`] の拒むもの、[`system::text_face`] の拒むもの、書けない出力先なら `End`
/// - 後: 出力先が NULL でなく大きさが 0 以下なら ERROR_INVALID_PARAMETER で 0、DC でないハンドルは最後のエラーを変えずに 0。出力先が NULL なら NUL も数えた長さ、他は大きさに収まる分と NUL を書いて、書いた長さ (NUL も数える) @test(sake::guests texttable::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdi>, (Hdc, DataLength, Va)) -> Result<Reply, End>)]
fn get_text_face_w(ctx: &mut Ctx<'_, '_, Gdi>, (dc, size, out): (Hdc, DataLength, Va)) -> Result<Reply, End> {
    const API: &str = "GetTextFaceW";
    if out.get() != 0 && size.0.cast_signed() <= 0 {
        return ctx.fail(WinError::INVALID_PARAMETER, 0);
    }
    if is_no_dc(ctx.dll(), dc.0) {
        return Ok(Reply::Return(0));
    }
    let mut name = if is_stock(ctx.dll(), TextDc::new(ctx.dll(), API, dc.0)?) { "System".encode_utf16().collect() } else {
        match source(ctx, API, dc.0)? {
            Source::Registered(ttf, ..) => ttf.family.iter().copied().take_while(|unit| *unit != 0).collect(),
            Source::Machine(_, _, face, logical) => {
                let bytes = system::text_face(&ctx.dll().system, face, logical).map_err(|error| system_error(API, error))?;
                wide(&bytes, face.code_page).ok_or(unsupported(API, Gdi32Case::UnmeasuredSystemFont))?
            }
        }
    };
    end_name(&mut name, (out.get() != 0).then(|| sake::guest::host_len(size.0)));
    if out.get() != 0 {
        let bytes: Vec<u8> = name.iter().flat_map(|unit| unit.to_le_bytes()).collect();
        written_true(ctx, API, out.get(), &bytes)?;
    }
    Ok(Reply::Return(u32::try_from(name.len()).map_err(|_| unsupported(API, Gdi32Case::TooWide))?))
}

#[cfg(kani)]
mod proofs;

#[cfg(test)]
mod tests {
    use super::{FontFile, Reader, script_tags, tables_at};

    /// 三つのゴシックの面の GSUB の札は漢字・かな・ラテンの三つで、メイリオはギリシャとキリルも持つこと。途中で切れた表は読めた札だけ。
    #[test]
    fn the_gothic_faces_reshape_three_scripts() {
        let tags = |name: &str, end: usize| {
            let bytes = sake_testkit::machine_font(name).unwrap();
            let file = FontFile::parse(&bytes).unwrap();
            let table = tables_at(&bytes, file.faces[0].directory).unwrap().get(*b"GSUB").unwrap().bytes;
            script_tags(&Reader { bytes: table.get(..end).unwrap_or(table) }).into_iter().map(u32::to_be_bytes).collect::<Vec<_>>()
        };
        assert_eq!(tags("msgothic.ttc", usize::MAX), [*b"hani", *b"kana", *b"latn"]);
        assert_eq!(tags("msgothic.ttc", 20), [*b"hani"]);
        assert_eq!(tags("msgothic.ttc", 5), [[0u8; 4]; 0]);
        assert_eq!(tags("meiryo.ttc", usize::MAX), [*b"cyrl", *b"grek", *b"hani", *b"kana", *b"latn"]);
    }
}
