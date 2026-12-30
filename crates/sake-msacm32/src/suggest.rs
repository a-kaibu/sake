//! 形式の勧め (acmFormatSuggest)。決まりは Windows 実機 (guest/acmstream.golden・guest/acmadmin.golden・guest/acmedge.golden・guest/acmforeign.golden) で測った。
//!
//! 管理は、元の形式を扱う駆動部に順に聞き、初めに勧めたものを写す。勧め方は駆動部ごとに違う ([`offer`])。

mod searching;
use self::searching::{wish, Source, search, asked};
mod offers;
use self::offers::offer;
use sake_msacm32_core::host::{Block, Offset};
use sake_num::{Absent, OrAbsent as _};
use sake::win::args::{AcmHandle, DataLength, Flags};
use super::{Msacm32, own};
use super::driver::{AcmDriver, INVALFLAG, INVALHANDLE, INVALPARAM, NOERROR, NOTPOSSIBLE, Place, every, load};
use sake_msacm32_core::format::{Codec, Fields, TAG_ALAW, TAG_GSM, TAG_IMA, TAG_MPEG, TAG_MS, TAG_PCM};
use super::own::Asked;
use sake::end::End;
use sake::guest::Va;
use sake::win::Reply;
use sake::win::env::abi::{self, Guest};
use sake::win::api::{Api, api};
use sake_msacm32_core::cases::Msacm32Case;
use sake::win::ctx::Ctx;
use sake::win::error::WinError;

#[cfg(kani)]
mod proofs;

/// 勧めの関数。
pub static APIS: [Api; 1] = [api!(Msacm32, "acmFormatSuggest", acm_format_suggest, loads Unmeasured)];

/// ACM_FORMATSUGGESTF_WFORMATTAG・NCHANNELS・NSAMPLESPERSEC・WBITSPERSAMPLE。
const SUGGEST_TAG: u32 = 0x0001_0000;
const SUGGEST_CHANNELS: u32 = 0x0002_0000;
const SUGGEST_RATE: u32 = 0x0004_0000;
const SUGGEST_BITS: u32 = 0x0008_0000;
/// ACM_FORMATSUGGESTF_TYPEMASK の中の、決まりの無い旗。
const SUGGEST_OTHER: u32 = 0x00F0_0000;
/// 初めの十六バイト (WAVEFORMAT と wBitsPerSample) と、その中の wBitsPerSample の位置。
const HEAD: u32 = 16;
const BITS_AT: u32 = 14;

/// 駆動部の勧め方。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Style {
    /// 二つの ADPCM (imaadp32.acm と msadp32.acm)。
    Adpcm(Codec),
    /// G.711 (msg711.acm)。
    Law,
    /// GSM 6.10 (msgsm32.acm)。
    Gsm,
    /// 復号だけの MPEG Layer-3 (l3codeca.acm)。
    Mpeg,
    /// PCM の変換 (msacm32.dll)。
    Converter,
}

/// 駆動部 `driver` の勧め方。
///
/// # 契約
/// - 後: PCM でない形式の種類で決まる @test(sake::guests acmadmin::the_default_host_matches_windows)
fn style(driver: &AcmDriver) -> Style {
    if driver.handles(TAG_IMA) {
        Style::Adpcm(Codec::Ima)
    } else if driver.handles(TAG_MS) {
        Style::Adpcm(Codec::Ms)
    } else if driver.handles(TAG_ALAW) {
        Style::Law
    } else if driver.handles(TAG_GSM) {
        Style::Gsm
    } else if driver.handles(TAG_MPEG) {
        Style::Mpeg
    } else {
        Style::Converter
    }
}

/// 呼び手の求め。決めていない欄は `None`。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Wish {
    /// wFormatTag。
    tag: Option<u16>,
    /// nChannels。
    channels: Option<u16>,
    /// nSamplesPerSec。
    rate: Option<u32>,
    /// wBitsPerSample。
    bits: Option<u16>,
    /// 決まりの無い旗があるか。
    other: bool,
    /// 写す先のバイト数。
    room: u32,
}

impl Wish {
    /// 形式 `[tag, channels, rate, bits]` が求めに合うか。
    ///
    /// # 契約
    /// - 後: 決めた欄が全て同じなら真 @kani(acm_wish_fits)
    fn fits(&self, shape: &Fields) -> bool {
        self.tag.is_none_or(|tag| tag == shape.tag)
            && self.channels.is_none_or(|channels| channels == shape.channels)
            && self.rate.is_none_or(|rate| rate == shape.rate)
            && self.bits.is_none_or(|bits| bits == shape.bits)
    }
}

/// 決めていない欄へ、駆動部が写す先に書く値。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
struct Filled {
    /// wFormatTag。
    tag: Option<u16>,
    /// nChannels。
    channels: Option<u16>,
    /// nSamplesPerSec。
    rate: Option<u32>,
    /// wBitsPerSample。
    bits: Option<u16>,
}

impl Filled {
    /// 前の駆動部の書いた `before` の上に、この値を書いた後の値。
    ///
    /// # 契約
    /// - 後: 欄ごとに、書いた値があればそれ、無ければ前の値 @kani(acm_filled_over)
    fn over(self, before: Filled) -> Filled {
        Filled { tag: self.tag.or(before.tag), channels: self.channels.or(before.channels), rate: self.rate.or(before.rate), bits: self.bits.or(before.bits) }
    }

    /// 写す先の中の位置と、そこへ書くバイト。
    ///
    /// # 契約
    /// - 後: 値のある欄だけ @test(sake::guests acmedge::the_default_host_matches_windows) @test(sake::guests acmleft::the_default_host_matches_windows)
    fn writes(self) -> Vec<(u32, Vec<u8>)> {
        let words = [(0, self.tag), (2, self.channels), (BITS_AT, self.bits)];
        let mut writes: Vec<(u32, Vec<u8>)> = words.into_iter().filter_map(|(at, word)| word.map(|word| (at, word.to_le_bytes().to_vec()))).collect();
        writes.extend(self.rate.map(|rate| (4, rate.to_le_bytes().to_vec())));
        writes
    }
}

/// 勧められなかった答え。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Refusal {
    /// 関数の値。
    answer: u32,
    /// 断るまでに書いた値。
    filled: Filled,
}

impl Refusal {
    /// 何も書かない答え。
    ///
    /// # 契約
    /// - 後: `answer` だけの答え @kani(acm_wish_fits)
    const fn new(answer: u32) -> Refusal {
        Refusal { answer, filled: Filled { tag: None, channels: None, rate: None, bits: None } }
    }
}

/// 駆動部が、勧める形式 `shape` の欄を、種類・チャンネル・周波数・ビット数の順に求め `wish` と比べる。
///
/// # 契約
/// - 拒む: 決めた欄が違えば、その前までの決めていない欄を書いて ACMERR_NOTPOSSIBLE
/// - 後: 全ての決めた欄が同じ @kani(acm_wish_fits) @test(sake::guests acmleft::the_default_host_matches_windows)
fn compare(wish: &Wish, shape: &Fields) -> Result<(), Refusal> {
    let (tag, channels, rate, bits) = (
        settled(wish.tag, shape.tag),
        settled(wish.channels, shape.channels),
        settled(wish.rate, shape.rate),
        settled(wish.bits, shape.bits),
    );
    let mut filled = Filled { tag: tag.1, ..Filled::default() };
    if tag.0 {
        filled.channels = channels.1;
        if channels.0 {
            filled.rate = rate.1;
            if rate.0 && bits.0 {
                return Ok(());
            }
        }
    }
    Err(Refusal { answer: NOTPOSSIBLE, filled })
}

/// 形式の一つの欄 `own` と、求めた値 `wished` を比べる。
///
/// # 契約
/// - 後: 求めた値が違わないかと、求めていないときに写す先へ書く `own` @kani(acm_wish_fits)
fn settled<T: PartialEq>(wished: Option<T>, own: T) -> (bool, Option<T>) {
    match wished {
        Some(wished) => (wished == own, None),
        None => (true, Some(own)),
    }
}

/// 関数の値と、写す先へ書く位置と中身。
type Written = (u32, Vec<(u32, Vec<u8>)>);

/// 勧めの答えを、関数の値と書くものにする。
///
/// # 契約
/// - 後: 勧めた形式の全てか、断るまでに駆動部が書いた欄 @test(sake::guests acmleft::the_default_host_matches_windows)
fn written(answer: Result<Vec<u8>, Refusal>) -> Written {
    match answer {
        Ok(bytes) => (NOERROR, vec![(0, bytes)]),
        Err(refusal) => (refusal.answer, refusal.filled.writes()),
    }
}

/// アプリが足した駆動部と並んで聞かれる、Windows に入っている駆動部の答え。
///
/// # 契約
/// - 拒む: 読めない形式は `End`。Windows の駆動部も扱う元が、扱わない形式なら `End`
/// - 後: 元の種類 `source` と求めた種類 `wished` の両方を扱う駆動部が無ければ `None`、他は [`search`] の答え @test(sake::guests acmuser::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 読むために借りる。ゲストの状態は変えない
#[flux_rs::spec(fn(&mut Ctx<Msacm32>, &str, Asked, u32, Option<u32>) -> Result<Option<_>, End>)]
pub(super) fn built_in(ctx: &mut Ctx<'_, '_, Msacm32>, api: &'static str, asked: Asked, source: u32, wished: Option<u32>) -> Result<Option<Written>, End> {
    let both = every().into_iter().any(|(_, driver)| driver.size(Some(source)).is_some() && (wished.is_none() || driver.size(wished).is_some()));
    if !both {
        return Ok(None);
    }
    let source = Source::read(ctx, api, asked.from)?;
    let mut wish = wish(ctx, asked.to, asked.room, asked.flags)?;
    wish.tag = wished.and_then(|tag| u16::try_from(tag).ok());
    Ok(Some(written(search(&source, &wish))))
}

/// acmFormatSuggest。
///
/// # 契約
/// - 拒む: 扱わない元の形式、読めないか書けない形式なら `End`
/// - 後: 知らない旗は MMSYSERR_INVALFLAG、NULL の形式は MMSYSERR_INVALPARAM、開いていない HACMDRIVER は MMSYSERR_INVALHANDLE、種類を 0 に決めるか、種類を決めずに、開いた駆動部か、駆動部を決めなければ PCM でない元の、最も大きい形式に足りない写す先は MMSYSERR_INVALPARAM (どれも最後のエラーは変えない)。他は [`asked`] か [`search`] の答えで、勧めがあれば写して MMSYSERR_NOERROR、無ければ断るまでに駆動部が書いた欄だけを写す @test(sake::guests acmstream::the_default_host_matches_windows) @test(sake::guests acmadmin::the_default_host_matches_windows) @test(sake::guests acmedge::the_default_host_matches_windows) @test(sake::guests acmforeign::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Msacm32>, (AcmHandle, Va, Va, DataLength, Flags)) -> Result<Reply, End>)]
fn acm_format_suggest(ctx: &mut Ctx<'_, '_, Msacm32>, (handle, from, to, room, flags): (AcmHandle, Va, Va, DataLength, Flags)) -> Result<Reply, End> {
    const API: &str = "acmFormatSuggest";
    if flags.0 & !(SUGGEST_TAG | SUGGEST_CHANNELS | SUGGEST_RATE | SUGGEST_BITS | SUGGEST_OTHER) != 0 {
        return Ok(Reply::Return(INVALFLAG));
    }
    if from.get() == 0 || to.get() == 0 {
        return Ok(Reply::Return(INVALPARAM));
    }
    let state = &ctx.dll().handles;
    let driver = state.opened(handle.0);
    if driver.is_none() && handle.0 != 0 && !state.opened_own.contains_key(&handle.0) {
        return Ok(Reply::Return(INVALHANDLE));
    }
    if driver.is_none()
        && let Some(reply) = own::suggest(ctx, API, Asked { handle: handle.0, from: from.get(), to: to.get(), room: room.0, flags: flags.0 })?
    {
        return Ok(reply);
    }
    // 求めた種類が 0 なら、管理は駆動部にも元の形式にも聞かずに断る。
    if flags.0 & SUGGEST_TAG != 0 && own::short(ctx, API, to.get())? == 0 {
        return Ok(Reply::Return(INVALPARAM));
    }
    let source = Source::read(ctx, API, from.get())?;
    load(ctx)?;
    let wish = wish(ctx, to.get(), room.0, flags.0)?;
    let answer = if let Some(driver) = driver {
        asked(ctx, driver, &source, &wish)?
    } else {
        // 種類を決めずに PCM でない元を渡すと、管理が先に、全ての形式の入る写す先かを見る。
        if wish.tag.is_none() && source.tag() != Some(TAG_PCM) && room.0 < Place::largest(None).max(ctx.dll().handles.own_largest(None)).absent_default(Absent::Empty) {
            return Ok(Reply::Return(INVALPARAM));
        }
        ctx.set_last_error(WinError::SUCCESS)?;
        search(&source, &wish)
    };
    let (answer, writes) = written(answer);
    for (at, bytes) in writes {
        abi::write_bytes(ctx.process(), ctx.env(), Va::new(Block(to.get()).field(Offset(at))), &bytes).or_unsupported(API, Msacm32Case::UnwritableOut)?;
    }
    Ok(Reply::Return(answer))
}
