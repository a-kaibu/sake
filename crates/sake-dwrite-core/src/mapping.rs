//! IDWriteFontFallback::MapCharacters: 文字の渡し手 (IDWriteTextAnalysisSource) に尋ねながら、範囲の初めを覆う書体を決める。
//!
//! 文字列はゲストの方法を呼んで読む ([`Seek::Source`])。呼ぶたびに答えを覚え ([`Mapping`])、初めから辿り直して次に要るものを決める。
//! 規則は [`crate::fallback`]。

#[cfg(test)]
mod tests;

use sake_font::sysface::FontFile;
use sake_save::Save;
use sake_winapi::args::{ComObject, DataLength, EnumNumber, Index};
use sake_winapi::guest::{Guest, Va};
use sake_winapi::portable::WordOut;
use sake_winapi::step::{Answer, Ask, Halt, Operation, Step};

use crate::cases::DwriteCase;
use crate::collections::{self, rows};
use crate::factory::system::Asked;
use crate::fallback::covering::{Cover, Lookup, Spoken, Wish, covering, tongue_of};
use crate::fallback::{self, Fallbacks, Tongue};
use crate::fonts::{Collections, FamilyRow, Look, family_named};
use crate::format::Design;
use crate::matching::Shape;
use crate::strings::STRING_LIMIT;
use crate::units::Origin;

/// S_OK。
const S_OK: u32 = 0;
/// E_INVALIDARG。
const E_INVALIDARG: u32 = 0x8007_0057;
/// 私用の文字の範囲。
const PRIVATE: core::ops::RangeInclusive<u32> = 0xE000..=0xF8FF;

/// 代わりの書体の決まりと集まりの表。
pub trait Table: collections::Table {
    /// ポインタ `this` が代わりの書体の決まりなら、その工場。
    fn fallback_factory(&self, this: ComObject) -> Option<u32>;
    /// 工場 `factory` が更新を確かめたか。工場でなければ `None`。
    fn renewed(&self, factory: u32) -> Option<bool>;
}

/// 方法が借りるもの。
pub struct Mapper<'a> {
    /// オブジェクトの表。
    pub table: &'a dyn Table,
    /// 機械の代わりの書体の表。
    pub fallbacks: &'static Fallbacks,
    /// 利用者の地域の言語。
    pub user: Tongue,
    /// 機械の書体の集まり。
    pub machine: &'static Collections,
    /// 機械の書体のファイル。
    pub files: &'a [FontFile],
    /// 呼び出し元のメモリ。
    pub guest: Guest<'a>,
}

/// 渡し手の、呼ぶ方法。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub enum Asking {
    /// GetTextAtPosition (範囲の初めから数えた位置)。
    Text(usize),
    /// QueryInterface。
    Query,
    /// GetLocaleName。
    Locale,
}

/// もとの家族を探す集まり。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct Base {
    /// 渡された集まり。
    collection: u32,
    /// 頼まれた名前の家族。
    row: &'static FamilyRow,
}

/// 文字を書体へ割り当てる途中。
#[derive(Clone, Debug, PartialEq, Eq, Save)]
pub struct Mapping {
    /// 工場。
    factory: u32,
    /// 渡し手。
    source: u32,
    /// 範囲の初めの位置。
    start: u32,
    /// 範囲の長さ。
    length: u32,
    /// もとの家族 (名前が無いか、集まりに無ければ `None`)。
    base: Option<Base>,
    /// 頼まれた形。
    wanted: Shape,
    /// 覆った長さの出力先。
    covered: Va,
    /// 書体の出力先。
    font: WordOut,
    /// 尋ねた順の、文字列の答え。
    answers: Vec<Vec<u16>>,
    /// 照会を済ませたか。
    queried: bool,
    /// 地域の答えの言語と、それが続く長さ (尋ねていなければ `None`)。
    tongue: Option<Spoken>,
    /// 呼んでいる方法。
    asking: Asking,
}

/// 殻への頼み。
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Seek {
    /// 渡し手 `source` の方法 `asking` を呼ぶ。`position` は文字列か地域を尋ねる位置。
    Source {
        /// 渡し手。
        source: u32,
        /// 方法。
        asking: Asking,
        /// 位置。
        position: u32,
    },
    /// 私用の文字に書体が無かった。プロセスで初めてなら最後のエラーを ERROR_FILE_NOT_FOUND にする。
    Private,
    /// 集まり (無ければ工場のいつもの集まり) の家族の書体を新しく作る。集まりと家族の参照は書体だけが持つ。
    Font {
        /// 工場。
        factory: u32,
        /// 集まり。
        collection: Option<u32>,
        /// 家族。
        row: &'static FamilyRow,
        /// 書体。
        look: Look,
    },
}

/// 頼みの答え。
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Sought {
    /// 渡し手の方法の結果と、渡した中身を読み戻したもの。
    Answered {
        /// 結果。
        result: u32,
        /// 中身。
        contents: Vec<Vec<u8>>,
    },
    /// 作ったポインタ (作らない頼みは 0)。
    Made(u32),
}

impl Ask for Seek {
    type Reply = Sought;
}

/// 頼みが済んだ後。
#[derive(Clone, Debug, PartialEq, Eq, Save)]
pub enum Then {
    /// 渡し手の答えで割り当てを進める。
    Source(Box<Mapping>),
    /// S_OK を返す。
    Done,
    /// 書体のポインタを `out` へ書いて S_OK。
    Written(WordOut),
}

fn refused(case: DwriteCase) -> Halt {
    Halt::Refused(case.into())
}

/// 32 ビットの数を長さにする。
fn wide(value: u32) -> Result<usize, Halt> {
    usize::try_from(value).map_err(|_| refused(DwriteCase::LongString))
}

/// 長さを 32 ビットの数にする。
fn narrow(value: usize) -> Result<u32, Halt> {
    u32::try_from(value).map_err(|_| refused(DwriteCase::LongString))
}

/// 渡し手の方法を頼む。
fn asked(mut mapping: Mapping, asking: Asking) -> Result<Step<Seek, Then>, Halt> {
    let position = match asking {
        Asking::Text(at) => Origin(mapping.start).at(narrow(at)?),
        Asking::Query | Asking::Locale => mapping.start,
    };
    mapping.asking = asking;
    Ok(Step::Ask(Seek::Source { source: mapping.source, asking, position }, Then::Source(Box::new(mapping))))
}

/// 覚えた答えで割り当てを進める: 足りなければ渡し手を呼び、足りれば覆った長さを書いて書体を頼む。
///
/// # 契約
/// - 後: 覆った長さと、新しい書体 (無ければ NULL のまま) を書いて S_OK。プロセスで初めて私用の文字に書体が無ければ、最後のエラーは ERROR_FILE_NOT_FOUND @test(tests::an_empty_range_needs_no_source) @test(sake::guests dwfall::the_default_host_matches_windows)
fn advance(mapper: &mut Mapper<'_>, mapping: Mapping) -> Result<Step<Seek, Then>, Halt> {
    let renewed = mapper.table.renewed(mapping.factory).ok_or_else(|| refused(DwriteCase::NotObject))?;
    let lookup = Lookup { tables: mapper.fallbacks, files: mapper.files, rows: rows(mapper.machine, Asked::USUAL.model, renewed) };
    let length = wide(mapping.length)?;
    let wish = Wish { base: mapping.base.map(|base| base.row), wanted: mapping.wanted, tongue: mapping.tongue, length, answers: &mapping.answers };
    let (to, cover) = match covering(lookup, wish) {
        Ok(Some(done)) => done,
        Ok(None) => return Ok(Step::Done(Answer::new(S_OK))),
        Err(fallback::Halt::Text(at)) => return asked(mapping, Asking::Text(at)),
        Err(fallback::Halt::Locale) => {
            let asking = if mapping.queried { Asking::Locale } else { Asking::Query };
            return asked(mapping, asking);
        }
        Err(fallback::Halt::Stop(halt)) => return Err(halt),
    };
    let to = narrow(to)?;
    mapper.guest.write(mapping.covered, &to.to_le_bytes())?;
    let (collection, row, look) = match cover {
        Cover::Nothing(point) if PRIVATE.contains(&point) => return Ok(Step::Ask(Seek::Private, Then::Done)),
        Cover::Nothing(_) => return Ok(Step::Done(Answer::new(S_OK))),
        Cover::Base(row, look) => (mapping.base.map(|base| base.collection), row, look),
        Cover::Stand(row, look) => (None, row, look),
    };
    Ok(Step::Ask(Seek::Font { factory: mapping.factory, collection, row, look }, Then::Written(mapping.font)))
}

/// 渡し手の方法が `result` を返して `contents` に答えた後の続き。
///
/// # 契約
/// - 後: 失敗の HRESULT か、形の違う地域の名前 (E_INVALIDARG) はそのまま答える (照会の失敗は除く)。他は答えを覚えて進む。長さ 0 の読める文字列か地域と、照会に応じる渡し手は扱わない @test(tests::a_source_that_answers_the_query_is_refused) @test(sake::guests dwfall::the_default_host_matches_windows) @test(sake::guests dwfallrun::the_default_host_matches_windows)
fn answered(mut mapper: Mapper<'_>, mut mapping: Mapping, result: u32, contents: &[Vec<u8>]) -> Result<Step<Seek, Then>, Halt> {
    let mut words = contents.iter().filter_map(|bytes| bytes.first_chunk()).map(|word| u32::from_le_bytes(*word));
    let (Some(first), Some(second)) = (words.next(), words.next()) else { return Err(refused(DwriteCase::StrangeSource)) };
    let failed = result.cast_signed() < 0;
    if mapping.asking == Asking::Query {
        if !failed {
            return Err(refused(DwriteCase::StrangeSource));
        }
        mapping.queried = true;
        return asked(mapping, Asking::Locale);
    }
    if failed {
        return Ok(Step::Done(Answer::new(result)));
    }
    if mapping.asking == Asking::Locale {
        let name = if second == 0 { Vec::new() } else { mapper.guest.wide_string(Va::new(second), STRING_LIMIT)?.ok_or_else(|| refused(DwriteCase::LongString))? };
        if first == 0 {
            return Err(refused(DwriteCase::StrangeSource));
        }
        let Some(tongue) = tongue_of(mapper.user, name) else { return Ok(Step::Done(Answer::new(E_INVALIDARG))) };
        mapping.tongue = Some(Spoken { tongue, reach: wide(first)? });
        return advance(&mut mapper, mapping);
    }
    let units = wide(second.clamp(1, mapping.length))?;
    let bytes = mapper.guest.read_vec(Va::new(first), units.saturating_mul(2))?;
    if second == 0 {
        return Err(refused(DwriteCase::StrangeSource));
    }
    mapping.answers.push(bytes.as_chunks().0.iter().map(|unit| u16::from_le_bytes(*unit)).collect());
    advance(&mut mapper, mapping)
}

/// IDWriteFontFallback::MapCharacters の引数。
type Args = (ComObject, ComObject, Index, DataLength, ComObject, Va, EnumNumber, EnumNumber, EnumNumber, Va, WordOut, Va);

/// # 契約
/// - 後: まず長さ 0、書体 NULL、倍率 1 を書く。NULL の渡し手、範囲に無い太さ・幅・傾きは E_INVALIDARG。空の範囲は S_OK。集まりが NULL ならもとの家族の名前は効かない。他は渡し手を呼ぶ @test(tests::an_empty_range_needs_no_source) @test(sake::guests dwfall::the_default_host_matches_windows) @test(sake::guests dwfallrun::the_default_host_matches_windows)
fn mapped(mut mapper: Mapper<'_>, (this, source, start, length, collection, family, weight, style, stretch, covered, font, scale): Args) -> Result<Step<Seek, Then>, Halt> {
    let factory = mapper.table.fallback_factory(this).ok_or_else(|| refused(DwriteCase::NotObject))?;
    mapper.guest.write(covered, &[0; 4])?;
    mapper.guest.write(font.at(), &font.encoded(0))?;
    mapper.guest.write(scale, &1f32.to_bits().to_le_bytes())?;
    if source.0 == 0 || !(Design { weight: weight.0, style: style.0, stretch: stretch.0, size: 1f32.to_bits() }).accepted() {
        return Ok(Step::Done(Answer::new(E_INVALIDARG)));
    }
    if length.0 == 0 {
        return Ok(Step::Done(Answer::new(S_OK)));
    }
    let families: &'static [FamilyRow] = if collection.0 == 0 {
        &[]
    } else {
        let (model, renewed) = mapper.table.collection(collection).ok_or_else(|| refused(DwriteCase::GuestCollection))?;
        rows(mapper.machine, model, renewed)
    };
    let mut base = None;
    if family.get() != 0 {
        let name = mapper.guest.wide_string(family, STRING_LIMIT)?.ok_or_else(|| refused(DwriteCase::LongString))?;
        base = family_named(families, &name).and_then(|index| families.get(index)).map(|row| Base { collection: collection.0, row });
    }
    let wanted = Shape { weight: weight.0.cast_signed(), stretch: stretch.0.cast_signed(), style: style.0.cast_signed() };
    let mapping = Mapping { factory, source: source.0, start: start.0, length: length.0, base, wanted, covered, font, answers: Vec::new(), queried: false, tongue: None, asking: Asking::Query };
    advance(&mut mapper, mapping)
}

/// IDWriteFontFallback::MapCharacters。
///
/// 後: まず長さ 0、書体 NULL、倍率 1 を書き、覆う書体を決めて書く。
pub struct MapCharacters;

impl Operation for MapCharacters {
    type Args = Args;
    type State<'a> = Mapper<'a>;
    type Ask = Seek;
    type Next = Then;

    fn start(mapper: Mapper<'_>, args: Args) -> Result<Step<Seek, Then>, Halt> {
        mapped(mapper, args)
    }

    fn resume(mut mapper: Mapper<'_>, next: Then, sought: Sought) -> Result<Step<Seek, Then>, Halt> {
        match (next, sought) {
            (Then::Source(mapping), Sought::Answered { result, contents }) => answered(mapper, *mapping, result, &contents),
            (Then::Done, Sought::Made(_)) => Ok(Step::Done(Answer::new(S_OK))),
            (Then::Written(out), Sought::Made(address)) => {
                mapper.guest.write(out.at(), &out.encoded(address))?;
                Ok(Step::Done(Answer::new(S_OK)))
            }
            (Then::Source(_), Sought::Made(_)) | (Then::Done | Then::Written(_), Sought::Answered { .. }) => Err(refused(DwriteCase::StrangeSource)),
        }
    }
}
