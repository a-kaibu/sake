//! 尋ねる形を読み、ドライバを順に探す。

use super::super::{Msacm32, own};
use super::super::driver::{AcmDriver, INVALPARAM, NODRIVER, NOTPOSSIBLE, Place, every, searched, touch};
use sake_msacm32_core::format::{Fields, Format, TAG_PCM};
use sake::end::End;
use sake::guest::Va;
use sake::win::env::abi::{self, Guest};
use sake::win::api::unsupported;
use sake_msacm32_core::cases::Msacm32Case;
use sake::win::ctx::Ctx;
use super::*;

/// 呼び手の求めを `to` から読む。
///
/// # 契約
/// - 拒む: 読めなければ `End`
/// - 後: 旗 `flags` の決めた欄だけを持つ求め @test(sake::guests acmedge::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 読むために借りる。ゲストの状態は変えない
#[flux_rs::spec(fn(&mut Ctx<Msacm32>, u32, u32, u32) -> Result<Wish, End>)]
pub(super) fn wish(ctx: &mut Ctx<'_, '_, Msacm32>, to: u32, room: u32, flags: u32) -> Result<Wish, End> {
    // 十六バイトに満たない写す先は、種類だけで答えが決まる。
    let words: [u32; 4] = if room >= HEAD {
        abi::read_value(ctx.process(), ctx.env(), Va::new(to)).or_unsupported("acmFormatSuggest", Msacm32Case::UnreadableArgs)?
    } else {
        let [low, high]: [u8; 2] = abi::read_value(ctx.process(), ctx.env(), Va::new(to)).or_unsupported("acmFormatSuggest", Msacm32Case::UnreadableArgs)?;
        [u32::from_le_bytes([low, high, 0, 0]), 0, 0, 0]
    };
    let fields = Fields::new(words);
    Ok(Wish {
        tag: (flags & SUGGEST_TAG != 0).then_some(fields.tag),
        channels: (flags & SUGGEST_CHANNELS != 0).then_some(fields.channels),
        rate: (flags & SUGGEST_RATE != 0).then_some(fields.rate),
        bits: (flags & SUGGEST_BITS != 0).then_some(fields.bits),
        other: flags & SUGGEST_OTHER != 0,
        room,
    })
}

/// 勧めを聞く元の形式。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Source {
    /// Windows の駆動部のどれかが扱う形式。
    Known(Format),
    /// Windows の駆動部のどれも扱わない種類 (Ogg Vorbis など)。種類の番号の他の欄は答えを変えない。
    Foreign,
}

impl Source {
    /// `from` の元の形式。
    ///
    /// # 契約
    /// - 拒む: 読めない形式か、標準でない形式か、[`Format::read`] の拒む形式なら `api` の `End`
    /// - 後: どの駆動部も扱わない種類なら [`Source::Foreign`]、他はその形式 @test(sake::guests acmforeign::the_default_host_matches_windows) @test(sake::guests acmedge::the_default_host_matches_windows)
    /// - 失敗: 変えうる ctx — 読むために借りる。ゲストの状態は変えない
    #[flux_rs::spec(fn(&mut Ctx<Msacm32>, &str, u32) -> Result<Source, End>)]
    pub(super) fn read(ctx: &mut Ctx<'_, '_, Msacm32>, api: &'static str, from: u32) -> Result<Source, End> {
        let tag = own::short(ctx, api, from)?;
        if every().iter().all(|(_, driver)| driver.size(Some(tag)).is_none()) {
            return Ok(Source::Foreign);
        }
        super::super::format::read(ctx, api, from)?.map(Source::Known).ok_or(unsupported(api, Msacm32Case::SuggestedShape))
    }

    /// 駆動部の扱う種類の番号。
    ///
    /// # 契約
    /// - 拒む: どの駆動部も扱わなければ `None`
    /// - 後: その形式の wFormatTag @test(sake::guests acmforeign::the_default_host_matches_windows)
    pub(super) const fn tag(&self) -> Option<u16> {
        match self {
            Source::Known(format) => Some(format.tag()),
            Source::Foreign => None,
        }
    }
}

/// 駆動部を決めない勧めを探す。
///
/// # 契約
/// - 拒む: 求めた形式を扱う駆動部が無ければ ACMERR_NOTPOSSIBLE、写す先がその形式の大きさに足りなければ MMSYSERR_INVALPARAM、元と求めた形式の両方を扱う駆動部が無いか、元をどの駆動部も扱わなければ MMSYSERR_NODRIVER。他は最後に聞いた駆動部の答えで、断った全ての駆動部が順に書いた値
/// - 後: 初めに勧めた駆動部の形式 @kani(acm_foreign_source) @test(sake::guests acmedge::the_default_host_matches_windows) @test(sake::guests acmleft::the_default_host_matches_windows)
pub(super) fn search(source: &Source, wish: &Wish) -> Result<Vec<u8>, Refusal> {
    let Some(size) = Place::largest(wish.tag.map(u32::from)) else { return Err(Refusal::new(NOTPOSSIBLE)) };
    if wish.tag.is_some() && wish.room < size {
        return Err(Refusal::new(INVALPARAM));
    }
    let mut refusal = Refusal::new(NODRIVER);
    let Source::Known(source) = source else { return Err(refusal) };
    let plain = source.tag() == TAG_PCM && wish.tag == Some(TAG_PCM);
    // PCM の変換だけに初めに聞き、断られたら、一覧の順に全ての駆動部 (終わりの PCM の変換も) に聞く。
    let first = searched().into_iter().take(1);
    for (_, driver) in first.chain(every()) {
        if !driver.handles(source.tag()) || !wish.tag.is_none_or(|tag| driver.handles(tag)) {
            continue;
        }
        // 形式を決めなければ、PCM の変換だけは自分の形式が入れば聞かれる。
        let least = if driver.is_codec() { size } else { driver.largest() };
        let next = if wish.room < least { Err(Refusal::new(INVALPARAM)) } else { offer(style(driver), source, wish) };
        let Err(next) = next else { return next };
        refusal = Refusal { answer: next.answer, filled: next.filled.over(refusal.filled) };
        if plain || next.answer == INVALPARAM {
            break;
        }
    }
    Err(refusal)
}

/// 開いた駆動部 `driver` の勧め。
///
/// # 契約
/// - 拒む: 扱わない種類を求めれば ACMERR_NOTPOSSIBLE、決めた種類か、決めなければその駆動部の最も大きい形式に写す先が足りなければ MMSYSERR_INVALPARAM、どの駆動部も扱わない元は ACMERR_NOTPOSSIBLE、他は [`offer`] の答え
/// - 後: [`offer`] の答え。最後のエラーは、種類を決めない小さい写す先と扱わない種類なら変えず、他は [`touch`] のとおり @test(sake::guests acmleft::the_default_host_matches_windows) @test(sake::guests acmforeign::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Msacm32>, &AcmDriver, &Source, &Wish) -> Result<Result<Vec<u8>, Refusal>, End>)]
pub(super) fn asked(ctx: &mut Ctx<'_, '_, Msacm32>, driver: &AcmDriver, source: &Source, wish: &Wish) -> Result<Result<Vec<u8>, Refusal>, End> {
    let Some(size) = driver.size(wish.tag.map(u32::from)) else { return Ok(Err(Refusal::new(NOTPOSSIBLE))) };
    if wish.tag.is_none() && wish.room < size {
        return Ok(Err(Refusal::new(INVALPARAM)));
    }
    touch(ctx, driver)?;
    Ok(match source {
        _ if wish.room < size => Err(Refusal::new(INVALPARAM)),
        Source::Known(source) => offer(style(driver), source, wish),
        Source::Foreign => Err(Refusal::new(NOTPOSSIBLE)),
    })
}
