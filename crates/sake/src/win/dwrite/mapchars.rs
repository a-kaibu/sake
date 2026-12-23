//! 書体に無い文字の代わりの書体 (IDWriteFontFallback): GetSystemFontFallback と MapCharacters。
//!
//! 文字列はゲストの IDWriteTextAnalysisSource を呼んで読む。呼ぶたびに答えを覚え ([`Mapping`])、初めから辿り直して次に要るものを決める。
//! 規則は [`super::fallback`]。

use super::api::{E_INVALIDARG, made, works};
use super::cases::DwriteCase;
use super::collection::{families, family_made, font_made, system_collection, usual_families};
use super::factory::{begun, string};
use super::fallback::{Bond, Fallbacks, Halt, JAPANESE_FALLBACK, Link, Stand, Tongue, WESTERN_FALLBACK, Walk, tongue, within};
use super::first::Work;
use super::fonts::{FamilyRow, FontRow, Look, family_named};
use super::format::Design;
use super::held::{dropped, kind_at, referenced};
use super::locale::{lower, tagged};
use super::matching::{Shape, first_of};
use super::object::{Asked, Home, Kind};
use super::text::{measured, read_items};
use super::{Dwrite, needs};
use crate::end::End;
use crate::guest::{Va, host_len, le_bytes};
use crate::run::CodePage;
use crate::win::Reply;
use crate::win::api::unsupported;
use crate::win::callback::{Arg, Callback, Then};
use crate::win::ctx::Ctx;
use crate::win::error::WinError;
use crate::win::ole32::com::S_OK;
use crate::win::state;

/// IDWriteFontFallback::MapCharacters。
const API: &str = "IDWriteFontFallback::MapCharacters";

/// 渡す側に、読む前に一度だけ照会されるインターフェイス (公開されていない。guest/dwfallrun.golden の query)。
const ASKED_SOURCE: [u32; 4] = [0x4A1B_37B6, 0x494D_E40B, 0xB1F5_5195, 0x7753_E9BA];

/// 渡す側の、呼んだ方法。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Asking {
    /// GetTextAtPosition。
    Text(usize),
    /// QueryInterface。
    Query,
    /// GetLocaleName。
    Locale,
}

/// 地域の答えの言語。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Spoken {
    /// 言語。
    pub(super) tongue: Tongue,
    /// 続く長さ。
    pub(super) reach: usize,
}

/// もとの家族を探す集まり。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Base {
    /// 渡された集まり。
    collection: u32,
    /// 頼まれた名前の家族。
    row: &'static FamilyRow,
}

/// 文字を書体へ割り当てる途中。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Mapping {
    /// 工場。
    factory: u32,
    /// 渡す側 (IDWriteTextAnalysisSource)。
    source: u32,
    /// 範囲の初めの位置。
    start: u32,
    /// 範囲の長さ。
    length: usize,
    /// もとの家族 (名前が無いか、集まりに無ければ `None`)。
    base: Option<Base>,
    /// 頼まれた形。
    wanted: Shape,
    /// 覆った長さの出力先。
    covered: Va,
    /// 書体の出力先。
    font: Va,
    /// 尋ねた順の、文字列の答え。
    answers: Vec<Vec<u16>>,
    /// 照会を済ませたか。
    queried: bool,
    /// 地域の答えの言語と、それが続く長さ (尋ねていなければ `None`)。
    tongue: Option<Spoken>,
    /// 呼んでいる方法。
    asking: Asking,
}

/// 機械の、代わりの書体の表。
///
/// # 契約
/// - 後: ANSI コードページごとの、測った機械の表 @test(sake::guests dwfall::the_default_host_matches_windows)
const fn machine(page: CodePage) -> &'static Fallbacks {
    match page {
        CodePage::Western => &WESTERN_FALLBACK,
        CodePage::Japanese => &JAPANESE_FALLBACK,
    }
}

/// 書体 `look` が `point` を持つか。
///
/// # 契約
/// - 拒む: 機械に無いか読めない書体のファイルなら `End`
/// - 後: 文字のグリフが 0 でなければ真 @test(sake::guests dwfall::the_default_host_matches_windows)
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: 文字はどの値でも (表を引くだけ)
#[flux_rs::spec(fn(&Ctx<Dwrite>, Look, u32) -> Result<bool, End>)]
fn holds(ctx: &Ctx<'_, '_, Dwrite>, look: Look, point: u32) -> Result<bool, End> {
    let (file, face) = needs::font_file(ctx, API, look)?;
    Ok(file.glyph(face, point).ok_or(unsupported(API, DwriteCase::BrokenFontFile))? != 0)
}

/// 家族 `row` の、`point` を持つ書体のうち、頼まれた形 `wanted` に最も合うもの。
///
/// # 契約
/// - 拒む: 機械に無いか読めない書体のファイルなら `End`
/// - 後: 持つ書体が無ければ `None` @test(sake::guests dwfall::the_default_host_matches_windows)
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: 文字はどの値でも (表を引くだけ)
#[flux_rs::spec(fn(&Ctx<Dwrite>, &FamilyRow, Shape, u32) -> Result<Option<Look>, End>)]
fn look_with(ctx: &Ctx<'_, '_, Dwrite>, row: &'static FamilyRow, wanted: Shape, point: u32) -> Result<Option<Look>, End> {
    let mut fonts = Vec::new();
    for font in row.real {
        if holds(ctx, Look { row: font, added: 0 }, point)? {
            fonts.push(*font);
        }
    }
    Ok(first_of(row, &fonts, wanted))
}

/// 代わりの家族 `stand` (集まりの行は `row`) の書体 `font` が、組の文字 `point` を持つか。
///
/// # 契約
/// - 後: 測った、無い文字の範囲の外なら真 @test(sake::guests dwfall::the_default_host_matches_windows) @test(sake::guests dwfallrun::the_default_host_matches_windows)
///
/// 篩型で絞らない: 文字はどの値でも (表を引くだけ)
#[flux_rs::spec(fn(&Stand, &FamilyRow, &FontRow, u32) -> bool)]
fn stands(stand: &Stand, row: &FamilyRow, font: &FontRow, point: u32) -> bool {
    for lack in stand.lacks {
        if row.fonts.get(host_len(lack.font)).is_some_and(|known| **known == *font) {
            return !within(lack.edges.as_chunks().0, point);
        }
    }
    true
}

/// 代わりの家族 `stand` (集まりの行は `row`) の、`point` を持つ書体のうち、頼まれた形 `wanted` に最も合うもの。
///
/// # 契約
/// - 拒む: 持つ書体が無ければ `None`
/// - 後: 持つ書体が無ければ `None` @test(sake::guests dwfall::the_default_host_matches_windows) @test(sake::guests dwfalljoin::the_default_host_matches_windows)
///
/// 篩型で絞らない: 文字はどの値でも (表を引くだけ)
#[flux_rs::spec(fn(&Stand, &FamilyRow, Shape, u32) -> Option<Look>)]
fn stand_with(stand: &Stand, row: &'static FamilyRow, wanted: Shape, point: u32) -> Option<Look> {
    let mut fonts = Vec::new();
    for font in row.real {
        if stands(stand, row, font, point) {
            fonts.push(*font);
        }
    }
    first_of(row, &fonts, wanted)
}

/// 文字を割り当てる頼み。
#[derive(Clone, Copy, Debug)]
pub(super) struct Wish<'a> {
    /// 工場。
    pub(super) factory: u32,
    /// もとの家族。
    pub(super) base: Option<&'static FamilyRow>,
    /// 頼まれた形。
    pub(super) wanted: Shape,
    /// 言語と、それが続く長さ (分かっていなければ `None`)。
    pub(super) tongue: Option<Spoken>,
    /// 範囲の長さ。
    pub(super) length: usize,
    /// 尋ねた順の、文字列の答え。
    pub(super) answers: &'a [Vec<u16>],
}

/// 範囲の初めを覆うもの。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Cover {
    /// もとの家族の書体。
    Base(&'static FamilyRow, Look),
    /// 代わりの家族の書体。
    Stand(&'static FamilyRow, Look),
    /// 書体が無い (初めの文字)。
    Nothing(u32),
}

/// 範囲の初めを覆うものと、覆う単位の数。
///
/// # 契約
/// - 拒む: 答えか言語が足りなければ、次に尋ねるもの。機械に無いか読めないもとの書体のファイル、集まりに無い代わりの家族なら `End`
/// - 後: 規則は [`super::fallback`]。空の範囲なら `None` @test(sake::guests dwfall::the_default_host_matches_windows) @test(sake::guests dwfallrun::the_default_host_matches_windows)
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: 文字列はどの並びでも (辿るだけ)
#[flux_rs::spec(fn(&Ctx<Dwrite>, Wish) -> Result<Option<(usize, Cover)>, Halt>)]
pub(super) fn covering(ctx: &Ctx<'_, '_, Dwrite>, wish: Wish<'_>) -> Result<Option<(usize, Cover)>, Halt> {
    let mut walk = Walk::new(wish.answers, wish.length)?;
    let tables = machine(ctx.core().code_page);
    let links = tables.language(Tongue::Other);
    let Some(first) = walk.at(0)? else { return Ok(None) };
    let (point, _) = first;
    let mut limit = wish.length;
    if let Some(row) = wish.base {
        if let Some(look) = look_with(ctx, row, wish.wanted, point)? {
            let to = walk.run(first, wish.length, |before, now| match links.link(before, now) {
                Link::Free => Ok(look_with(ctx, row, wish.wanted, now)? == Some(look)),
                Link::Held => holds(ctx, look, now),
                Link::Kept => Ok(true),
            })?;
            return Ok(Some((to, Cover::Base(row, look))));
        }
        limit = walk.ahead(|walk| walk.run(first, wish.length, |before, now| Ok(links.link(before, now) != Link::Free || look_with(ctx, row, wish.wanted, now)?.is_none())))?;
    }
    let Spoken { tongue, reach } = wish.tongue.ok_or(Halt::Locale)?;
    let language = tables.language(tongue);
    let opening = language.opening(point);
    let to = walk.ahead(|walk| walk.reach(first, limit.min(reach), |before, now| language.follows(opening, before, now)))?;
    let Some(stand) = opening.stand.and_then(|stand| tables.stands.get(stand)) else { return Ok(Some((to, Cover::Nothing(point)))) };
    let rows = usual_families(ctx, API, wish.factory)?;
    let name: Vec<u16> = stand.name.encode_utf16().collect();
    let row = family_named(rows, &name).and_then(|index| rows.get(index)).ok_or(unsupported(API, DwriteCase::EmptyFamily))?;
    let look = stand_with(stand, row, wish.wanted, point).ok_or(unsupported(API, DwriteCase::EmptyFamily))?;
    let to = walk.run(first, to, |before, now| {
        Ok(match links.link(before, now) {
            Link::Free => stand_with(stand, row, wish.wanted, now) == Some(look),
            Link::Held => language.group(now).is_some_and(|(_, group)| group.bond != Bond::Own || group.stand.is_some()) && stands(stand, row, look.row, now),
            Link::Kept => true,
        })
    })?;
    Ok(Some((to, Cover::Stand(row, look))))
}

/// 地域の名前 `name` の言語。空の名前は利用者の地域で、機械ごとに決まる。
///
/// # 契約
/// - 拒む: 形の違う名前なら `None`
/// - 後: 英字を小文字にした名前の [`tongue`] @test(sake::guests dwfall::the_default_host_matches_windows)
///
/// 篩型で絞らない: 名前はどの並びでも (比べるだけ)
#[flux_rs::spec(fn(CodePage, Vec<u16>) -> Option<Tongue>)]
pub(super) fn tongue_of(page: CodePage, mut name: Vec<u16>) -> Option<Tongue> {
    if name.is_empty() {
        return Some(match page {
            CodePage::Western => Tongue::Other,
            CodePage::Japanese => Tongue::Japanese,
        });
    }
    if !tagged(&name) {
        return None;
    }
    for unit in &mut name {
        *unit = lower(*unit);
    }
    Some(tongue(&name))
}

/// 渡す側の、`asking` の方法を呼ぶ。
///
/// # 契約
/// - 拒む: 渡す側の仮想関数の表を読めなければ access violation
/// - 後: 方法を呼び、答えの続きは [`source_answered`] @test(sake::guests dwfall::the_default_host_matches_windows) @test(sake::guests dwfallrun::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 読むために借りる
///
/// 篩型で絞らない: 渡す側の番地はどの値でも (ゲストのメモリを読むだけ)
#[flux_rs::spec(fn(&mut Ctx<Dwrite>, Box<Mapping>, Asking) -> Result<Reply, End>)]
fn ask(ctx: &mut Ctx<'_, '_, Dwrite>, mut mapping: Box<Mapping>, asking: Asking) -> Result<Reply, End> {
    let empty = || Arg::Block(vec![0; 4]);
    let (slot, args) = match asking {
        Asking::Query => (0u32, vec![Arg::Block(le_bytes(&ASKED_SOURCE)), empty()]),
        Asking::Text(at) => (3, vec![Arg::Value(mapping.position(at)?), empty(), empty()]),
        Asking::Locale => (6, vec![Arg::Value(mapping.start), empty(), empty()]),
    };
    let target = match ctx.method_at(mapping.source, slot)? {
        Ok(target) => target,
        Err(reply) => return Ok(reply),
    };
    let args = core::iter::once(Arg::Value(mapping.source)).chain(args).collect();
    mapping.asking = asking;
    Ok(Reply::Call(Callback { target, args, then: Then::Mapping(mapping) }))
}

impl Mapping {
    /// 範囲の `at` 番目の単位の位置。
    ///
    /// # 契約
    /// - 拒む: 32 ビットに収まらなければ `End`
    /// - 後: 範囲の初めの位置に足したもの @test(sake::guests dwfall::the_default_host_matches_windows)
    /// - 失敗: 何も変えない
    ///
    /// 篩型で絞らない: 位置はどの値でも (範囲を確かめる)
    #[flux_rs::spec(fn(&Self, usize) -> Result<u32, End>)]
    fn position(&self, at: usize) -> Result<u32, End> {
        Ok(self.start.wrapping_add(measured(at)?))
    }
}

/// 覚えた答えで割り当てを進める: 足りなければ渡す側を呼び、足りれば答えを書いて戻る。
///
/// # 契約
/// - 拒む: [`covering`] の `End`。書けない出力先は access violation
/// - 後: 覆った長さと、新しい書体 (無ければ NULL のまま) を書いて S_OK。プロセスで初めて私用の文字に書体が無ければ、最後のエラーは ERROR_FILE_NOT_FOUND @test(sake::guests dwfall::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書体を作った後で書く途中で止まる
///
/// 篩型で絞らない: 答えはどの並びでも (辿るだけ)
#[flux_rs::spec(fn(&mut Ctx<Dwrite>, Box<Mapping>) -> Result<Reply, End>)]
fn advance(ctx: &mut Ctx<'_, '_, Dwrite>, mapping: Box<Mapping>) -> Result<Reply, End> {
    let wish = Wish { factory: mapping.factory, base: mapping.base.map(|base| base.row), wanted: mapping.wanted, tongue: mapping.tongue, length: mapping.length, answers: &mapping.answers };
    let (to, cover) = match covering(ctx, wish) {
        Ok(Some(done)) => done,
        Ok(None) => return Ok(Reply::Return(S_OK)),
        Err(Halt::Text(at)) => return ask(ctx, mapping, Asking::Text(at)),
        Err(Halt::Locale) if mapping.queried => return ask(ctx, mapping, Asking::Locale),
        Err(Halt::Locale) => return ask(ctx, mapping, Asking::Query),
        Err(Halt::End(end)) => return Err(end),
    };
    let (covered, font) = (mapping.covered, mapping.font);
    if let Err(reply) = ctx.write_or_raise(covered, &measured(to)?.to_le_bytes())? {
        return Ok(reply);
    }
    let (collection, row, look) = match cover {
        Cover::Nothing(point) => {
            if (0xE000..=0xF8FF).contains(&point) && ctx.dll_mut().first.does(Work::Private) {
                ctx.set_last_error(WinError::FILE_NOT_FOUND)?;
            }
            return Ok(Reply::Return(S_OK));
        }
        Cover::Base(row, look) => (mapping.base.map(|base| base.collection), row, look),
        Cover::Stand(row, look) => (None, row, look),
    };
    let collection = if let Some(collection) = collection {
        referenced(ctx, API, collection)?;
        collection
    } else {
        system_collection(ctx, API, mapping.factory, Asked::USUAL)?
    };
    let family = family_made(ctx, API, collection, row)?;
    let reply = font_made(ctx, API, font, (Home { collection, family }, look))?;
    dropped(ctx, API, family)?;
    dropped(ctx, API, collection)?;
    Ok(reply)
}

/// 渡す側の方法が `result` を返して `contents` に答えた後の続き。
///
/// # 契約
/// - 拒む: 長さ 0 の読める文字列か地域、照会に応じる渡す側なら `End`。答えの指す先を読めなければ access violation
/// - 後: 失敗の HRESULT か、形の違う地域の名前 (E_INVALIDARG) はそのまま答える (照会の失敗は除く)。他は答えを覚えて進む @test(sake::guests dwfall::the_default_host_matches_windows) @test(sake::guests dwfallrun::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 読むために借りる
///
/// 篩型で絞らない: ゲストの方法の答えはどの値でも (符号で分けるだけ)
#[flux_rs::spec(fn(&mut Ctx<Dwrite>, Box<Mapping>, u32, &[Vec<u8>]) -> Result<Reply, End>)]
pub(in crate::win) fn source_answered(ctx: &mut Ctx<'_, '_, Dwrite>, mut mapping: Box<Mapping>, result: u32, contents: &[Vec<u8>]) -> Result<Reply, End> {
    let words: Vec<u32> = contents.iter().filter_map(|bytes| bytes.first_chunk()).map(|word| u32::from_le_bytes(*word)).collect();
    let (Some(first), Some(second)) = (words.first().copied(), words.get(1).copied()) else { return Err(state("渡す側の答え")) };
    let failed = result.cast_signed() < 0;
    if mapping.asking == Asking::Query {
        if !failed {
            return Err(unsupported(API, DwriteCase::StrangeSource));
        }
        mapping.queried = true;
        return ask(ctx, mapping, Asking::Locale);
    }
    if failed {
        return Ok(Reply::Return(result));
    }
    if mapping.asking == Asking::Locale {
        let name = if second == 0 {
            Vec::new()
        } else {
            match string(ctx, API, Va::new(second))? {
                Ok(name) => name,
                Err(reply) => return Ok(reply),
            }
        };
        if first == 0 {
            return Err(unsupported(API, DwriteCase::StrangeSource));
        }
        mapping.tongue = tongue_of(ctx.core().code_page, name).map(|tongue| Spoken { tongue, reach: host_len(first) });
        return if mapping.tongue.is_some() { advance(ctx, mapping) } else { Ok(Reply::Return(E_INVALIDARG)) };
    }
    let most = measured(mapping.length)?;
    let units = match read_items(ctx, Va::new(first), (second.clamp(1, most), 2))? {
        Ok(bytes) => bytes.as_chunks().0.iter().map(|unit| u16::from_le_bytes(*unit)).collect(),
        Err(reply) => return Ok(reply),
    };
    if second == 0 {
        return Err(unsupported(API, DwriteCase::StrangeSource));
    }
    mapping.answers.push(units);
    advance(ctx, mapping)
}

/// IDWriteFontFallback::MapCharacters。
///
/// # 契約
/// - 拒む: 代わりの書体のオブジェクトでないポインタ、ゲストの書体の集まり、終わらない名前なら `End`。書けない出力先と読めない名前は access violation
/// - 後: まず長さ 0、書体 NULL、倍率 1 を書く。NULL の渡す側、範囲に無い太さ・幅・傾きは E_INVALIDARG。空の範囲は S_OK。集まりが NULL ならもとの家族の名前は効かない。他は渡す側を呼んで [`advance`] @test(sake::guests dwfall::the_default_host_matches_windows) @test(sake::guests dwfallrun::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 出力先を書いた後で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Dwrite>, (u32, u32, u32, u32, u32, Va, u32, u32, u32, Va, Va, Va)) -> Result<Reply, End>)]
pub(super) fn map_characters(ctx: &mut Ctx<'_, '_, Dwrite>, (this, source, start, length, collection, family, weight, style, stretch, covered, font, scale): (u32, u32, u32, u32, u32, Va, u32, u32, u32, Va, Va, Va)) -> Result<Reply, End> {
    let Kind::Fallback { factory } = kind_at(ctx, API, this)? else { return Err(unsupported(API, DwriteCase::NotObject)) };
    let factory = *factory;
    for (out, word) in [(covered, 0), (font, 0), (scale, 1f32.to_bits())] {
        if let Err(reply) = ctx.write_or_raise(out, &word.to_le_bytes())? {
            return Ok(reply);
        }
    }
    if source == 0 || !(Design { weight, style, stretch, size: 1f32.to_bits() }).accepted() {
        return Ok(Reply::Return(E_INVALIDARG));
    }
    if length == 0 {
        return Ok(Reply::Return(S_OK));
    }
    let rows: &'static [FamilyRow] = if collection == 0 {
        &[]
    } else if matches!(ctx.dll().objects.kind_ref(collection), Some(Kind::Collection { .. })) {
        families(ctx, API, collection)?
    } else {
        return Err(unsupported(API, DwriteCase::GuestCollection));
    };
    let mut base = None;
    if family.get() != 0 {
        let name = match string(ctx, API, family)? {
            Ok(name) => name,
            Err(reply) => return Ok(reply),
        };
        base = family_named(rows, &name).and_then(|index| rows.get(index)).map(|row| Base { collection, row });
    }
    let wanted = Shape { weight: weight.cast_signed(), stretch: stretch.cast_signed(), style: style.cast_signed() };
    let mapping = Mapping { factory, source, start, length: host_len(length), base, wanted, covered, font, answers: Vec::new(), queried: false, tongue: None, asking: Asking::Query };
    advance(ctx, Box::new(mapping))
}

/// IDWriteFactory2::GetSystemFontFallback。
///
/// # 契約
/// - 拒む: 工場でないポインタなら `End`。書けない出力先なら access violation
/// - 後: 工場の参照を一つ持つ、呼ぶたびに新しいオブジェクトを書いて S_OK。プロセスで初めてなら最後のエラーは 0 @test(sake::guests dwfall::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 工場の参照を増やした後で、区画を作るか書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Dwrite>, (u32, Va)) -> Result<Reply, End>)]
pub(super) fn get_system_font_fallback(ctx: &mut Ctx<'_, '_, Dwrite>, (this, out): (u32, Va)) -> Result<Reply, End> {
    const FALLBACK: &str = "IDWriteFactory::GetSystemFontFallback";
    if let Err(reply) = begun(ctx, FALLBACK, this, out)? {
        return Ok(reply);
    }
    works(ctx, Work::Fallback)?;
    referenced(ctx, FALLBACK, this)?;
    made(ctx, out, Kind::Fallback { factory: this })
}
