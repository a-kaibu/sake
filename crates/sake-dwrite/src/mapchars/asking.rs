//! IDWriteFontFallback::MapCharacters の、文字の渡し手に尋ねながら進む方法。

use sake::win::portable::WordOut;
use sake::win::{leaf, Reply, state};
use super::super::api::{E_INVALIDARG, made, works};
use super::super::cases::DwriteCase;
use super::super::collection::{families, family_made, font_made, system_collection};
use super::super::factory::{begun, string};
use sake_dwrite_core::units::Origin;
use super::super::fallback::Halt;
use super::super::first::Work;
use super::super::fonts::{FamilyRow, family_named};
use super::super::format::Design;
use super::super::held::{dropped, kind_at, referenced};
use super::super::matching::Shape;
use super::super::object::{Home, Kind};
use sake_dwrite_core::factory::system::Asked;
use super::super::text::{measured, read_items};
use super::super::{Dwrite, Next};
use sake::end::End;
use sake::guest::{Va, host_len, le_bytes};
use sake::win::api::unsupported;
use sake::win::args::{ComObject, DataLength, EnumNumber, Index};
use sake::win::callback::Arg;
use sake::win::ctx::Ctx;
use sake::win::error::WinError;
use sake::win::ole32::com::S_OK;
use super::{API, ASKED_SOURCE, Asking, Spoken, Base, Mapping, Wish, Cover, covering, tongue_of};

/// 渡す側の、`asking` の方法を呼ぶ。
///
/// # 契約
/// - 拒む: 渡す側の仮想関数の表を読めなければ access violation
/// - 後: 方法を呼び、答えの続きは [`source_answered`] @test(sake::guests dwfall::the_default_host_matches_windows) @test(sake::guests dwfallrun::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 読むために借りる
#[flux_rs::spec(fn(&mut Ctx<Dwrite>, Mapping, Asking) -> Result<Reply, End>)]
fn ask(ctx: &mut Ctx<'_, '_, Dwrite>, mut mapping: Mapping, asking: Asking) -> Result<Reply, End> {
    let empty = || Arg::Block(vec![0; 4]);
    let (slot, args) = match asking {
        Asking::Query => (0u32, vec![Arg::Block(le_bytes(&ASKED_SOURCE)), empty()]),
        Asking::Text(at) => (3, vec![Arg::Value(mapping.position(at)?), empty(), empty()]),
        Asking::Locale => (6, vec![Arg::Value(mapping.start), empty(), empty()]),
    };
    let target = match ctx.method_at(ComObject(mapping.source), slot)? {
        Ok(target) => target,
        Err(reply) => return Ok(reply),
    };
    let args = core::iter::once(Arg::Value(mapping.source)).chain(args).collect();
    mapping.asking = asking;
    Ok(leaf::call(ctx, target, args, &Next::Mapping(Box::new(mapping))))
}

impl Mapping {
    /// 範囲の `at` 番目の単位の位置。
    ///
    /// # 契約
    /// - 拒む: 32 ビットに収まらなければ `End`
    /// - 後: 範囲の初めの位置に足したもの @test(sake::guests dwfall::the_default_host_matches_windows)
    fn position(&self, at: usize) -> Result<u32, End> {
        Ok(Origin(self.start).at(measured(at)?))
    }
}

/// 覚えた答えで割り当てを進める: 足りなければ渡す側を呼び、足りれば答えを書いて戻る。
///
/// # 契約
/// - 拒む: [`covering`] の `End`。書けない出力先は access violation
/// - 後: 覆った長さと、新しい書体 (無ければ NULL のまま) を書いて S_OK。プロセスで初めて私用の文字に書体が無ければ、最後のエラーは ERROR_FILE_NOT_FOUND @test(sake::guests dwfall::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Dwrite>, Mapping) -> Result<Reply, End>)]
fn advance(ctx: &mut Ctx<'_, '_, Dwrite>, mapping: Mapping) -> Result<Reply, End> {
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
/// - 失敗: 変えうる ctx — 読むために借りる
#[flux_rs::spec(fn(&mut Ctx<Dwrite>, Mapping, u32, &[Vec<u8>]) -> Result<Reply, End>)]
pub(crate) fn source_answered(ctx: &mut Ctx<'_, '_, Dwrite>, mut mapping: Mapping, result: u32, contents: &[Vec<u8>]) -> Result<Reply, End> {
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
/// - 失敗: 変えうる ctx — 出力先を書いた後で止まる
#[flux_rs::spec(fn(&mut Ctx<Dwrite>, (ComObject, ComObject, Index, DataLength, ComObject, Va, EnumNumber, EnumNumber, EnumNumber, Va, WordOut, Va)) -> Result<Reply, End>)]
pub(crate) fn map_characters(ctx: &mut Ctx<'_, '_, Dwrite>, (this, source, start, length, collection, family, weight, style, stretch, covered, font, scale): (ComObject, ComObject, Index, DataLength, ComObject, Va, EnumNumber, EnumNumber, EnumNumber, Va, WordOut, Va)) -> Result<Reply, End> {
    let Kind::Fallback { factory } = kind_at(ctx, API, this.0)? else { return Err(unsupported(API, DwriteCase::NotObject)) };
    let factory = *factory;
    for (out, bytes) in [(covered, &[0; 4][..]), (font.at(), &*font.encoded(0)), (scale, &1f32.to_bits().to_le_bytes())] {
        if let Err(reply) = ctx.write_or_raise(out, bytes)? {
            return Ok(reply);
        }
    }
    if source.0 == 0 || !(Design { weight: weight.0, style: style.0, stretch: stretch.0, size: 1f32.to_bits() }).accepted() {
        return Ok(Reply::Return(E_INVALIDARG));
    }
    if length.0 == 0 {
        return Ok(Reply::Return(S_OK));
    }
    let rows: &'static [FamilyRow] = if collection.0 == 0 {
        &[]
    } else if matches!(ctx.dll().objects.kind_ref(collection.0), Some(Kind::Collection { .. })) {
        families(ctx, API, collection.0)?
    } else {
        return Err(unsupported(API, DwriteCase::GuestCollection));
    };
    let mut base = None;
    if family.get() != 0 {
        let name = match string(ctx, API, family)? {
            Ok(name) => name,
            Err(reply) => return Ok(reply),
        };
        base = family_named(rows, &name).and_then(|index| rows.get(index)).map(|row| Base { collection: collection.0, row });
    }
    let wanted = Shape { weight: weight.0.cast_signed(), stretch: stretch.0.cast_signed(), style: style.0.cast_signed() };
    let mapping = Mapping { factory, source: source.0, start: start.0, length: host_len(length.0), base, wanted, covered, font, answers: Vec::new(), queried: false, tongue: None, asking: Asking::Query };
    advance(ctx, mapping)
}

/// IDWriteFactory2::GetSystemFontFallback。
///
/// # 契約
/// - 拒む: 工場でないポインタなら `End`。書けない出力先なら access violation
/// - 後: 工場の参照を一つ持つ、呼ぶたびに新しいオブジェクトを書いて S_OK。プロセスで初めてなら最後のエラーは 0 @test(sake::guests dwfall::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Dwrite>, (ComObject, WordOut)) -> Result<Reply, End>)]
pub(crate) fn get_system_font_fallback(ctx: &mut Ctx<'_, '_, Dwrite>, (this, out): (ComObject, WordOut)) -> Result<Reply, End> {
    const FALLBACK: &str = "IDWriteFactory::GetSystemFontFallback";
    if let Err(reply) = begun(ctx, FALLBACK, this.0, out)? {
        return Ok(reply);
    }
    works(ctx, Work::Fallback)?;
    referenced(ctx, FALLBACK, this.0)?;
    made(ctx, out, Kind::Fallback { factory: this.0 })
}
