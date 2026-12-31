//! 尋ねる形を読み、ドライバを順に探す。

use sake_winapi::guest::{Guest, Va};
use sake_winapi::step::{Halt, refuse_fault};

use super::offers::offer;
use super::{HEAD, Refusal, SUGGEST_BITS, SUGGEST_CHANNELS, SUGGEST_OTHER, SUGGEST_RATE, SUGGEST_TAG, Wish, style};
use crate::answers::{INVALPARAM, NODRIVER, NOTPOSSIBLE};
use crate::builtin::{AcmDriver, Place, every, searched};
use crate::cases::Msacm32Case;
use crate::format::{Fields, Format, TAG_PCM};
use crate::reading::{format, short};

/// 呼び手の求めを `to` から読む。旗 `flags` の決めた欄だけを持つ。
pub(super) fn wish(guest: &mut Guest<'_>, to: Va, room: u32, flags: u32) -> Result<Wish, Halt> {
    // 十六バイトに満たない写す先は、種類だけで答えが決まる。
    let words: [u32; 4] = if room >= HEAD {
        refuse_fault(guest.words::<4>(to), Msacm32Case::UnreadableArgs)?
    } else {
        let [low, high] = refuse_fault(guest.read::<2>(to), Msacm32Case::UnreadableArgs)?;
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
    /// `from` の元の形式。どの駆動部も扱わない種類なら [`Source::Foreign`]。標準でない形式は扱わない。
    pub(super) fn read(guest: &mut Guest<'_>, from: Va) -> Result<Source, Halt> {
        let tag = short(guest, from)?;
        if every().iter().all(|(_, driver)| driver.size(Some(tag)).is_none()) {
            return Ok(Source::Foreign);
        }
        format(guest, from)?.map(Source::Known).ok_or(Halt::Refused(Msacm32Case::SuggestedShape.into()))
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

/// 開いた駆動部 `driver` の勧めと、その駆動部を使ったか (別のファイルの駆動部を使うと最後のエラーが 0 になる)。扱わない種類を求めれば
/// ACMERR_NOTPOSSIBLE、決めた種類か、決めなければその駆動部の最も大きい形式に写す先が足りなければ MMSYSERR_INVALPARAM。
pub(super) fn asked(driver: &AcmDriver, source: &Source, wish: &Wish) -> (Result<Vec<u8>, Refusal>, bool) {
    let Some(size) = driver.size(wish.tag.map(u32::from)) else { return (Err(Refusal::new(NOTPOSSIBLE)), false) };
    if wish.tag.is_none() && wish.room < size {
        return (Err(Refusal::new(INVALPARAM)), false);
    }
    let offered = match source {
        _ if wish.room < size => Err(Refusal::new(INVALPARAM)),
        Source::Known(source) => offer(style(driver), source, wish),
        Source::Foreign => Err(Refusal::new(NOTPOSSIBLE)),
    };
    (offered, driver.is_codec())
}
