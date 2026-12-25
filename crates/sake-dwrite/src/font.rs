//! 書体 (IDWriteFont から IDWriteFont3) の方法。

use super::api::{answered, created, made};
use super::cases::DwriteCase;
use super::file::file_made;
use super::fonts::{Look, Texts, Word};
use super::held::{factory_of, factory_mut, font_at, referenced};
use super::object::{Face, FontFace, Kind};
use super::text::given;
use super::{Dwrite, needs};
use sake::end::End;
use sake::guest::{Va, le_bytes};
use sake::win::Reply;
use sake::win::api::unsupported;
use sake::win::args::{ComObject, EnumNumber, Number};
use sake::win::ctx::Ctx;
use sake::win::ole32::com::S_OK;

/// 情報の文字列の番号 (DWRITE_INFORMATIONAL_STRING_ID) が指すもの。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Information {
    /// 名前表の、この番号の文字列。
    Name(u16),
    /// meta の表の、この印の並び。
    Scripts([u8; 4]),
}

/// 番号 `id` の情報の文字列が指すもの。
///
/// # 契約
/// - 拒む: 文字列の無い番号 (0 と 22 以上) なら `None`
/// - 後: 名前表の番号か meta の印 @kani(dwrite_information_ids) @test(sake::guests dwfont::the_default_host_matches_windows)
///
/// 篩型で絞らない: 番号はどの値でも (表を引くだけ)
pub(super) const fn information(id: u32) -> Option<Information> {
    Some(match id {
        1 => Information::Name(0),
        2 => Information::Name(5),
        3 => Information::Name(7),
        4 => Information::Name(8),
        5 => Information::Name(9),
        6 => Information::Name(12),
        7 => Information::Name(10),
        8 => Information::Name(11),
        9 => Information::Name(13),
        10 => Information::Name(14),
        11 => Information::Name(1),
        12 => Information::Name(2),
        13 => Information::Name(16),
        14 => Information::Name(17),
        15 => Information::Name(19),
        16 => Information::Name(4),
        17 => Information::Name(6),
        18 => Information::Name(20),
        19 => Information::Name(21),
        20 => Information::Scripts(*b"dlng"),
        21 => Information::Scripts(*b"slng"),
        _ => return None,
    })
}

/// 名前表の言語 `language` の地域の名前。
///
/// # 契約
/// - 拒む: 測った書体に無い言語なら `None`
/// - 後: 0x409 は en-us、0x411 は ja-jp @test(sake::guests dwfont::the_default_host_matches_windows)
///
/// 篩型で絞らない: 言語はどの値でも (場合を分けるだけ)
const fn locale_of(language: u16) -> Option<&'static str> {
    match language {
        0x0409 => Some("en-us"),
        0x0411 => Some("ja-jp"),
        _ => None,
    }
}

/// IDWriteFont::GetFontFamily。
///
/// # 契約
/// - 拒む: 書体でないポインタなら `End`。書けない出力先なら access violation
/// - 後: 持っている家族の参照を一つ増やして、そのポインタを書いて S_OK @test(sake::guests dwobj::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Dwrite>, (ComObject, Va)) -> Result<Reply, End>)]
pub(super) fn get_font_family_of(ctx: &mut Ctx<'_, '_, Dwrite>, (this, out): (ComObject, Va)) -> Result<Reply, End> {
    const API: &str = "IDWriteFont::GetFontFamily";
    let (_, home) = font_at(ctx, API, this.0)?;
    if let Err(reply) = ctx.write_or_raise(out, &[0; 4])? {
        return Ok(reply);
    }
    referenced(ctx, API, home.family)?;
    answered(ctx, out, home.family)
}

/// IDWriteFont::GetWeight。
///
/// # 契約
/// - 拒む: 書体でないポインタなら `End`
/// - 後: 太さ (足した太字の模倣は 700) @test(sake::guests dwfonts::the_default_host_matches_windows) @test(sake::guests dwsim::the_default_host_matches_windows)
/// - 変える: なし
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Dwrite>, (ComObject,)) -> Result<Reply, End>)]
pub(super) fn get_weight(ctx: &mut Ctx<'_, '_, Dwrite>, (this,): (ComObject,)) -> Result<Reply, End> {
    let (look, _) = font_at(ctx, "IDWriteFont::GetWeight", this.0)?;
    Ok(Reply::Return(look.look_number(Word::Weight)))
}

/// IDWriteFont::GetStretch。
///
/// # 契約
/// - 拒む: 書体でないポインタなら `End`
/// - 後: 幅 @test(sake::guests dwfonts::the_default_host_matches_windows) @test(sake::guests dwsim::the_default_host_matches_windows)
/// - 変える: なし
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Dwrite>, (ComObject,)) -> Result<Reply, End>)]
pub(super) fn get_stretch(ctx: &mut Ctx<'_, '_, Dwrite>, (this,): (ComObject,)) -> Result<Reply, End> {
    let (look, _) = font_at(ctx, "IDWriteFont::GetStretch", this.0)?;
    Ok(Reply::Return(look.look_number(Word::Stretch)))
}

/// IDWriteFont::GetStyle。
///
/// # 契約
/// - 拒む: 書体でないポインタなら `End`
/// - 後: 傾き (足した斜体の模倣は 1) @test(sake::guests dwfonts::the_default_host_matches_windows) @test(sake::guests dwsim::the_default_host_matches_windows)
/// - 変える: なし
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Dwrite>, (ComObject,)) -> Result<Reply, End>)]
pub(super) fn get_style(ctx: &mut Ctx<'_, '_, Dwrite>, (this,): (ComObject,)) -> Result<Reply, End> {
    let (look, _) = font_at(ctx, "IDWriteFont::GetStyle", this.0)?;
    Ok(Reply::Return(look.look_number(Word::Style)))
}

/// IDWriteFont::IsSymbolFont。
///
/// # 契約
/// - 拒む: 書体でないポインタなら `End`
/// - 後: 記号の書体なら 1 @test(sake::guests dwfonts::the_default_host_matches_windows) @test(sake::guests dwsim::the_default_host_matches_windows)
/// - 変える: なし
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Dwrite>, (ComObject,)) -> Result<Reply, End>)]
pub(super) fn is_symbol_font(ctx: &mut Ctx<'_, '_, Dwrite>, (this,): (ComObject,)) -> Result<Reply, End> {
    let (look, _) = font_at(ctx, "IDWriteFont::IsSymbolFont", this.0)?;
    Ok(Reply::Return(look.look_number(Word::Symbol)))
}

/// IDWriteFont::GetSimulations。
///
/// # 契約
/// - 拒む: 書体でないポインタなら `End`
/// - 後: 表の模倣と足した模倣 @test(sake::guests dwfonts::the_default_host_matches_windows) @test(sake::guests dwsim::the_default_host_matches_windows)
/// - 変える: なし
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Dwrite>, (ComObject,)) -> Result<Reply, End>)]
pub(super) fn get_simulations(ctx: &mut Ctx<'_, '_, Dwrite>, (this,): (ComObject,)) -> Result<Reply, End> {
    let (look, _) = font_at(ctx, "IDWriteFont::GetSimulations", this.0)?;
    Ok(Reply::Return(look.look_number(Word::Simulations)))
}

/// IDWriteFont::GetMetrics。
///
/// # 契約
/// - 拒む: 書体でないポインタなら `End`。書けない出力先なら access violation
/// - 後: 設計の寸法の 10 語を書く。最後のエラーは変えない @test(sake::guests dwfonts::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Dwrite>, (ComObject, Va)) -> Result<Reply, End>)]
pub(super) fn get_metrics(ctx: &mut Ctx<'_, '_, Dwrite>, (this, out): (ComObject, Va)) -> Result<Reply, End> {
    let (look, _) = font_at(ctx, "IDWriteFont::GetMetrics", this.0)?;
    Ok(ctx.write_or_raise(out, &le_bytes(&look.row.metrics))?.err().unwrap_or(Reply::Return(0)))
}

/// IDWriteFont::GetFaceNames。
///
/// # 契約
/// - 拒む: 書体でないポインタなら `End`。書けない出力先なら access violation
/// - 後: 地域ごとの書体の名前の新しい文字列を書いて S_OK。最後のエラーは変えない @test(sake::guests dwfonts::the_default_host_matches_windows) @test(sake::guests dwsim::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 文字列を作った後で書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Dwrite>, (ComObject, Va)) -> Result<Reply, End>)]
pub(super) fn get_face_names(ctx: &mut Ctx<'_, '_, Dwrite>, (this, out): (ComObject, Va)) -> Result<Reply, End> {
    let (look, _) = font_at(ctx, "IDWriteFont::GetFaceNames", this.0)?;
    if let Err(reply) = ctx.write_or_raise(out, &[0; 4])? {
        return Ok(reply);
    }
    made(ctx, out, Kind::Strings(look.names()))
}

/// IDWriteFont::GetInformationalStrings。
///
/// # 契約
/// - 拒む: 書体でないポインタか、機械に無いか読めない書体のファイルか、測っていない言語の文字列なら `End`。書けない出力先なら access violation
/// - 後: まず文字列を NULL、在るかを 0 にする。書体のファイルに在れば新しい文字列と 1 を書く。答えは常に S_OK で、最後のエラーは変えない @test(sake::guests dwfont::the_default_host_matches_windows) @test(sake::guests dwobj::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 文字列を作った後で書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Dwrite>, (ComObject, EnumNumber, Va, Va)) -> Result<Reply, End>)]
pub(super) fn get_informational_strings(ctx: &mut Ctx<'_, '_, Dwrite>, (this, id, out, exists): (ComObject, EnumNumber, Va, Va)) -> Result<Reply, End> {
    const API: &str = "IDWriteFont::GetInformationalStrings";
    let (look, _) = font_at(ctx, API, this.0)?;
    for place in [out, exists] {
        if let Err(reply) = ctx.write_or_raise(place, &[0; 4])? {
            return Ok(reply);
        }
    }
    let Some(information) = information(id.0) else { return Ok(Reply::Return(S_OK)) };
    let (file, face) = needs::font_file(ctx, API, look)?;
    let texts: Texts = match information {
        Information::Name(id) => {
            let mut texts = Vec::new();
            for (language, text) in file.strings(face, id).ok_or(unsupported(API, DwriteCase::BrokenFontFile))? {
                texts.push((locale_of(language).ok_or(unsupported(API, DwriteCase::StrangeLanguage))?.to_owned(), text));
            }
            texts
        }
        Information::Scripts(tag) => file.script_tags(face, tag).ok_or(unsupported(API, DwriteCase::BrokenFontFile))?.into_iter().map(|script| (String::new(), script.encode_utf16().collect())).collect(),
    };
    if texts.is_empty() {
        return Ok(Reply::Return(S_OK));
    }
    if let Err(reply) = ctx.write_or_raise(exists, &1u32.to_le_bytes())? {
        return Ok(reply);
    }
    made(ctx, out, Kind::Strings(texts))
}

/// 文字のグリフ `glyph` の、文字が在るかの答え。
///
/// # 契約
/// - 後: グリフ 0 (無い文字) なら 0、他は 1 @kani(dwrite_known_glyphs)
#[flux_rs::spec(fn(u16) -> u32{v: v <= 1})]
pub(super) const fn present(glyph: u16) -> u32 {
    if glyph == 0 { 0 } else { 1 }
}

/// IDWriteFont::HasCharacter。
///
/// # 契約
/// - 拒む: 書体でないポインタか、機械に無いか読めない書体のファイルなら `End`。書けない出力先なら access violation
/// - 後: 文字のグリフが 0 でなければ 1、他は 0 を書いて S_OK。最後のエラーは変えない @test(sake::guests dwfont::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Dwrite>, (ComObject, Number, Va)) -> Result<Reply, End>)]
pub(super) fn has_character(ctx: &mut Ctx<'_, '_, Dwrite>, (this, point, exists): (ComObject, Number, Va)) -> Result<Reply, End> {
    const API: &str = "IDWriteFont::HasCharacter";
    let (look, _) = font_at(ctx, API, this.0)?;
    if let Err(reply) = ctx.write_or_raise(exists, &[0; 4])? {
        return Ok(reply);
    }
    let (file, face) = needs::font_file(ctx, API, look)?;
    let glyph = file.glyph(face, point.0).ok_or(unsupported(API, DwriteCase::BrokenFontFile))?;
    given(ctx, exists, &[present(glyph)])
}

/// IDWriteFont::CreateFontFace。
///
/// # 契約
/// - 拒む: 書体でないポインタなら `End`。書けない出力先なら access violation
/// - 後: 同じ工場で鍵の同じ実体が生きていれば参照を一つ増やしてそのポインタを、無ければ新しい実体を書いて S_OK。新しい実体は工場の参照を一つと、自分のファイルを持つ。最後のエラーは変えない @test(sake::guests dwobj::the_default_host_matches_windows) @test(sake::guests dwhold::the_default_host_matches_windows) @test(sake::guests dwsim::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 実体を作った後で書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Dwrite>, (ComObject, Va)) -> Result<Reply, End>)]
pub(super) fn create_font_face(ctx: &mut Ctx<'_, '_, Dwrite>, (this, out): (ComObject, Va)) -> Result<Reply, End> {
    const API: &str = "IDWriteFont::CreateFontFace";
    let (look, home) = font_at(ctx, API, this.0)?;
    if let Err(reply) = ctx.write_or_raise(out, &[0; 4])? {
        return Ok(reply);
    }
    let factory = factory_of(ctx, API, home.collection)?;
    let face = faced(ctx, API, factory, look)?;
    answered(ctx, out, face)
}

/// 工場 `factory` の、書体 `look` の実体の新しい参照。鍵の同じ実体が生きていればそれ、無ければ工場の参照を一つと自分のファイルを持つ新しい実体。
#[flux_rs::spec(fn(&mut Ctx<Dwrite>, &str, u32, Look) -> Result<u32, End>)]
pub(super) fn faced(ctx: &mut Ctx<'_, '_, Dwrite>, api: &'static str, factory: u32, look: Look) -> Result<u32, End> {
    let known = factory_mut(ctx, api, factory)?.faces.iter().find(|(key, _)| *key == look.key()).map(|(_, face)| *face);
    if let Some(face) = known {
        referenced(ctx, api, face)?;
        return Ok(face);
    }
    let file = file_made(ctx, look.row)?;
    referenced(ctx, api, factory)?;
    let face = created(ctx, Face::Main, Kind::FontFace { face: FontFace { factory, look, file }, tables: Vec::new() })?;
    factory_mut(ctx, api, factory)?.faces.push((look.key(), face));
    Ok(face)
}
