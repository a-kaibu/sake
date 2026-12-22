//! 形式の勧め (acmFormatSuggest)。決まりは Windows 実機 (guest/acmstream.golden・guest/acmadmin.golden・guest/acmedge.golden・guest/acmforeign.golden) で測った。
//!
//! 管理は、元の形式を扱う駆動部に順に聞き、初めに勧めたものを写す。勧め方は駆動部ごとに違う ([`offer`])。

use super::{Msacm32, own};
use super::driver::{AcmDriver, INVALFLAG, INVALHANDLE, INVALPARAM, NODRIVER, NOERROR, NOTPOSSIBLE, NOTSUPPORTED, Place, every, load, searched, touch};
use super::format::{Adpcm, Codec, Fields, Format, TAG_ALAW, TAG_GSM, TAG_IMA, TAG_MPEG, TAG_MS, TAG_PCM, TAG_ULAW, bits, channels};
use super::own::Asked;
use super::pcm::{Bits, Channels, Pcm};
use crate::end::End;
use crate::guest::Va;
use crate::win::Reply;
use crate::win::abi::{self, Guest};
use crate::win::api::{Api, api, unsupported};
use crate::win::cases::Msacm32Case;
use crate::win::ctx::Ctx;
use crate::win::error::WinError;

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
/// GSM 6.10 の、ブロックのバイト数とフレームの数。
const GSM_ALIGN: u16 = 65;
const GSM_SAMPLES: u16 = 320;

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
///
/// 篩型で絞らない: 実機の語はどの値でも (比べるだけ)
#[flux_rs::spec(fn(&AcmDriver) -> Style)]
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
    ///
    /// 篩型で絞らない: 欄はどの値でも (比べるだけ)
    #[flux_rs::spec(fn(&Self, &Fields) -> bool)]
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
    ///
    /// 篩型で絞らない: 欄はどの値でも (選ぶだけ)
    #[flux_rs::spec(fn(Self, Filled) -> Filled)]
    fn over(self, before: Filled) -> Filled {
        Filled { tag: self.tag.or(before.tag), channels: self.channels.or(before.channels), rate: self.rate.or(before.rate), bits: self.bits.or(before.bits) }
    }

    /// 写す先の中の位置と、そこへ書くバイト。
    ///
    /// # 契約
    /// - 後: 値のある欄だけ @test(sake::guests acmedge::the_default_host_matches_windows) @test(sake::guests acmleft::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 欄はどの値でも (並べるだけ)
    #[flux_rs::spec(fn(Self) -> Vec<(u32, Vec<u8>)>)]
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
    ///
    /// 篩型で絞らない: 答えはどの値でも (置くだけ)
    #[flux_rs::spec(fn(u32) -> Refusal)]
    const fn new(answer: u32) -> Refusal {
        Refusal { answer, filled: Filled { tag: None, channels: None, rate: None, bits: None } }
    }
}

/// 駆動部が、勧める形式 `shape` の欄を、種類・チャンネル・周波数・ビット数の順に求め `wish` と比べる。
///
/// # 契約
/// - 拒む: 決めた欄が違えば、その前までの決めていない欄を書いて ACMERR_NOTPOSSIBLE
/// - 後: 全ての決めた欄が同じ @kani(acm_wish_fits) @test(sake::guests acmleft::the_default_host_matches_windows)
///
/// 篩型で絞らない: 欄はどの値でも (比べるだけ)
#[flux_rs::spec(fn(&Wish, &Fields) -> Result<(), Refusal>)]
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
///
/// 篩型で絞らない: 欄はどの値でも (比べるだけ)
#[flux_rs::spec(fn(Option<T>, T) -> (bool, Option<T>))]
fn settled<T: PartialEq>(wished: Option<T>, own: T) -> (bool, Option<T>) {
    match wished {
        Some(wished) => (wished == own, None),
        None => (true, Some(own)),
    }
}

/// 勧め方 `style` の駆動部が、元の形式 `source` と求め `wish` に勧める形式のバイト。`wish` の種類はその駆動部の扱うもの。
///
/// # 契約
/// - 拒む: 決まりの無い旗は msadp32.acm の他は MMSYSERR_NOTSUPPORTED。扱わない元の形式か、求めに合う変換が無ければ ACMERR_NOTPOSSIBLE
/// - 後: PCM の変換はどの周波数 (0 も) でも求めのとおりの PCM、圧縮はチャンネルと周波数を元と同じにした標準の形式、伸張は元と同じチャンネルと周波数の 16 ビットか求めの 8 ビットの PCM @test(sake::guests acmedge::the_default_host_matches_windows) @test(sake::guests acmadmin::the_default_host_matches_windows) @test(sake::guests acmleft::the_default_host_matches_windows)
///
/// 篩型で絞らない: 欄はどの値でも (合わなければ拒む)
#[flux_rs::spec(fn(Style, &Format, &Wish) -> Result<Vec<u8>, Refusal>)]
fn offer(style: Style, source: &Format, wish: &Wish) -> Result<Vec<u8>, Refusal> {
    if wish.other && style != Style::Adpcm(Codec::Ms) {
        return Err(Refusal::new(NOTSUPPORTED));
    }
    match (style, source) {
        (Style::Converter, Format::Pcm(pcm)) => converted(*pcm, wish),
        (Style::Adpcm(codec), Format::Pcm(pcm)) => packed(codec, *pcm, wish),
        (Style::Adpcm(codec), Format::Adpcm(adpcm)) if adpcm.fields().tag == codec.tag() => unpacked(codec, adpcm, wish),
        (Style::Law, Format::Pcm(pcm)) => law(*pcm, wish),
        (Style::Gsm, Format::Pcm(pcm)) => gsm(*pcm, wish),
        (Style::Mpeg, Format::Pcm(_)) => Err(mpeg(wish)),
        (Style::Adpcm(_) | Style::Converter | Style::Law | Style::Gsm | Style::Mpeg, Format::Adpcm(_)) => Err(Refusal::new(NOTPOSSIBLE)),
    }
}

/// PCM の変換の勧め。
///
/// # 契約
/// - 拒む: PCM でない形式か、1・2 でないチャンネルか、8・16 でないビット数を求めれば [`compare`] の答え
/// - 後: 決めていない欄は元と同じ @test(sake::guests acmedge::the_default_host_matches_windows) @test(sake::guests acmleft::the_default_host_matches_windows)
///
/// 篩型で絞らない: 欄はどの値でも (合わなければ拒む)
#[flux_rs::spec(fn(Pcm, &Wish) -> Result<Vec<u8>, Refusal>)]
fn converted(pcm: Pcm, wish: &Wish) -> Result<Vec<u8>, Refusal> {
    let count = wish.channels.and_then(channels).unwrap_or(pcm.channels);
    let depth = wish.bits.and_then(bits).unwrap_or(pcm.bits);
    let shape = Fields::pcm(count, wish.rate.unwrap_or(pcm.rate.get()), depth);
    compare(wish, &shape).map(|()| shape.bytes())
}

/// 二つの ADPCM の圧縮の勧め。
///
/// # 契約
/// - 拒む: 求めに合わなければ、imaadp32.acm は [`compare`] の答え、msadp32.acm は何も書かずに ACMERR_NOTPOSSIBLE
/// - 後: チャンネルと周波数が元と同じ標準の形式 @test(sake::guests acmedge::the_default_host_matches_windows) @test(sake::guests acmleft::the_default_host_matches_windows)
///
/// 篩型で絞らない: 欄はどの値でも (合わなければ拒む)
#[flux_rs::spec(fn(Codec, Pcm, &Wish) -> Result<Vec<u8>, Refusal>)]
fn packed(codec: Codec, pcm: Pcm, wish: &Wish) -> Result<Vec<u8>, Refusal> {
    let Some(adpcm) = Adpcm::standard(codec, pcm.channels, pcm.rate) else { return Err(Refusal::new(NOTPOSSIBLE)) };
    match (compare(wish, &adpcm.fields()), codec) {
        (Ok(()), Codec::Ima | Codec::Ms) => Ok(adpcm.bytes()),
        (Err(refusal), Codec::Ima) => Err(refusal),
        (Err(_), Codec::Ms) => Err(Refusal::new(NOTPOSSIBLE)),
    }
}

/// 二つの ADPCM の伸張の勧め。
///
/// # 契約
/// - 拒む: 求めに合わなければ [`compare`] の答え。msadp32.acm は、チャンネルか周波数が違えば何も書かない
/// - 後: 元と同じチャンネルと周波数の、16 ビットか求めの 8 ビットの PCM @test(sake::guests acmedge::the_default_host_matches_windows) @test(sake::guests acmleft::the_default_host_matches_windows)
///
/// 篩型で絞らない: 欄はどの値でも (合わなければ拒む)
#[flux_rs::spec(fn(Codec, &Adpcm, &Wish) -> Result<Vec<u8>, Refusal>)]
fn unpacked(codec: Codec, adpcm: &Adpcm, wish: &Wish) -> Result<Vec<u8>, Refusal> {
    let shape = Fields::pcm(adpcm.channels(), adpcm.fields().rate, wish.bits.and_then(bits).unwrap_or(Bits::Sixteen));
    let moved = !Wish { bits: None, ..*wish }.fits(&shape);
    if codec == Codec::Ms && moved {
        return Err(Refusal::new(NOTPOSSIBLE));
    }
    compare(wish, &shape).map(|()| shape.bytes())
}

/// 復号だけの MPEG Layer-3 の答え。
///
/// # 契約
/// - 後: ACMERR_NOTPOSSIBLE で、種類が合えば、決めていない種類と、決めていない (0 の) ビット数を書く @test(sake::guests acmleft::the_default_host_matches_windows)
///
/// 篩型で絞らない: 欄はどの値でも (比べるだけ)
#[flux_rs::spec(fn(&Wish) -> Refusal)]
fn mpeg(wish: &Wish) -> Refusal {
    let mut refusal = Refusal::new(NOTPOSSIBLE);
    if wish.tag.is_none_or(|tag| tag == TAG_MPEG) {
        refusal.filled = Filled { tag: wish.tag.is_none().then_some(TAG_MPEG), bits: wish.bits.is_none().then_some(0), channels: None, rate: None };
    }
    refusal
}

/// G.711 の勧め。種類を決めなければ A-law。
///
/// # 契約
/// - 拒む: 16 ビットでない元なら何も書かずに ACMERR_NOTPOSSIBLE、求めに合わなければ [`compare`] の答え
/// - 後: 一つの標本が一バイトの WAVEFORMATEX で、cbSize は 0 @kani(acm_law_shapes) @test(sake::guests acmedge::the_default_host_matches_windows) @test(sake::guests acmleft::the_default_host_matches_windows)
///
/// 篩型で絞らない: 欄はどの値でも (合わなければ拒む)
#[flux_rs::spec(fn(Pcm, &Wish) -> Result<Vec<u8>, Refusal>)]
fn law(pcm: Pcm, wish: &Wish) -> Result<Vec<u8>, Refusal> {
    if pcm.bits != Bits::Sixteen {
        return Err(Refusal::new(NOTPOSSIBLE));
    }
    let tag = if wish.tag == Some(TAG_ULAW) { TAG_ULAW } else { TAG_ALAW };
    let shape = law_fields(tag, pcm);
    compare(wish, &shape).map(|()| {
        let mut bytes = shape.bytes();
        bytes.extend(0u16.to_le_bytes());
        bytes
    })
}

/// G.711 の標準の欄。
///
/// # 契約
/// - 後: ブロックはチャンネルの数、平均はそれと周波数の (32 ビットで回る) 積 @kani(acm_law_shapes)
///
/// 篩型で絞らない: 種類の番号はどの値でも (置くだけ)
#[flux_rs::spec(fn(u16, Pcm) -> Fields)]
const fn law_fields(tag: u16, pcm: Pcm) -> Fields {
    let (count, rate) = (pcm.channels.number(), pcm.rate.get());
    Fields { tag, channels: count, rate, average: rate.wrapping_mul(pcm.channels.count()), align: count, bits: 8 }
}

/// GSM 6.10 の勧め。
///
/// # 契約
/// - 拒む: 二つのチャンネルなら何も書かずに ACMERR_NOTPOSSIBLE、求めに合わなければ [`compare`] の答え
/// - 後: 65 バイトに 320 フレームの GSM610WAVEFORMAT @kani(acm_law_shapes) @test(sake::guests acmedge::the_default_host_matches_windows) @test(sake::guests acmleft::the_default_host_matches_windows)
///
/// 篩型で絞らない: 欄はどの値でも (合わなければ拒む)
#[flux_rs::spec(fn(Pcm, &Wish) -> Result<Vec<u8>, Refusal>)]
fn gsm(pcm: Pcm, wish: &Wish) -> Result<Vec<u8>, Refusal> {
    let Some(shape) = gsm_fields(pcm) else { return Err(Refusal::new(NOTPOSSIBLE)) };
    compare(wish, &shape).map(|()| {
        let mut bytes = shape.bytes();
        for word in [2, GSM_SAMPLES] {
            bytes.extend(word.to_le_bytes());
        }
        bytes
    })
}

/// GSM 6.10 の標準の欄。
///
/// # 契約
/// - 拒む: 二つのチャンネルなら `None`
/// - 後: 平均は、周波数とブロックのバイト数の積を、フレームの数で割った切り捨ての値 @kani(acm_law_shapes)
///
/// 篩型で絞らない: 周波数はどの値でも (64 ビットで掛ける)
#[flux_rs::spec(fn(Pcm) -> Option<Fields>)]
fn gsm_fields(pcm: Pcm) -> Option<Fields> {
    if pcm.channels != Channels::Mono {
        return None;
    }
    let bytes = u64::from(pcm.rate.get()).checked_mul(u64::from(GSM_ALIGN))?.checked_div(u64::from(GSM_SAMPLES))?;
    Some(Fields { tag: TAG_GSM, channels: 1, rate: pcm.rate.get(), average: u32::try_from(bytes).ok()?, align: GSM_ALIGN, bits: 0 })
}

/// 呼び手の求めを `to` から読む。
///
/// # 契約
/// - 拒む: 読めなければ `End`
/// - 後: 旗 `flags` の決めた欄だけを持つ求め @test(sake::guests acmedge::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 読むために借りる。ゲストの状態は変えない
///
/// 篩型で絞らない: 番地はどの値でも (読めなければ拒む)
#[flux_rs::spec(fn(&mut Ctx<Msacm32>, u32, u32, u32) -> Result<Wish, End>)]
fn wish(ctx: &mut Ctx<'_, '_, Msacm32>, to: u32, room: u32, flags: u32) -> Result<Wish, End> {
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
enum Source {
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
    /// - 変える: ctx
    /// - 失敗: 変えうる ctx — 読むために借りる。ゲストの状態は変えない
    ///
    /// 篩型で絞らない: 番地はどの値でも (読めなければ拒む)
    #[flux_rs::spec(fn(&mut Ctx<Msacm32>, &str, u32) -> Result<Source, End>)]
    fn read(ctx: &mut Ctx<'_, '_, Msacm32>, api: &'static str, from: u32) -> Result<Source, End> {
        let tag = own::short(ctx, api, from)?;
        if every().iter().all(|(_, driver)| driver.size(Some(tag)).is_none()) {
            return Ok(Source::Foreign);
        }
        Format::read(ctx, api, from)?.map(Source::Known).ok_or(unsupported(api, Msacm32Case::SuggestedShape))
    }

    /// 駆動部の扱う種類の番号。
    ///
    /// # 契約
    /// - 拒む: どの駆動部も扱わなければ `None`
    /// - 後: その形式の wFormatTag @test(sake::guests acmforeign::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 番号を写すだけ
    #[flux_rs::spec(fn(&Self) -> Option<u16>)]
    const fn tag(&self) -> Option<u16> {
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
///
/// 篩型で絞らない: 欄はどの値でも (合わなければ拒む)
#[flux_rs::spec(fn(&Source, &Wish) -> Result<Vec<u8>, Refusal>)]
fn search(source: &Source, wish: &Wish) -> Result<Vec<u8>, Refusal> {
    let Some(size) = every().into_iter().filter_map(|(_, driver)| driver.size(wish.tag.map(u32::from))).max() else { return Err(Refusal::new(NOTPOSSIBLE)) };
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
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 最後のエラーを書く途中で止まる
///
/// 篩型で絞らない: 欄はどの値でも (合わなければ拒む)
#[flux_rs::spec(fn(&mut Ctx<Msacm32>, &AcmDriver, &Source, &Wish) -> Result<Result<Vec<u8>, Refusal>, End>)]
fn asked(ctx: &mut Ctx<'_, '_, Msacm32>, driver: &AcmDriver, source: &Source, wish: &Wish) -> Result<Result<Vec<u8>, Refusal>, End> {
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

/// 関数の値と、写す先へ書く位置と中身。
type Written = (u32, Vec<(u32, Vec<u8>)>);

/// 勧めの答えを、関数の値と書くものにする。
///
/// # 契約
/// - 後: 勧めた形式の全てか、断るまでに駆動部が書いた欄 @test(sake::guests acmleft::the_default_host_matches_windows)
///
/// 篩型で絞らない: 番地と値はどの値でも (書くだけ)
#[flux_rs::spec(fn(Result<Vec<u8>, Refusal>) -> _)]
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
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 読むために借りる。ゲストの状態は変えない
///
/// 篩型で絞らない: 番号はどの値でも (比べるだけ)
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
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 形式を書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Msacm32>, (u32, u32, u32, u32, u32)) -> Result<Reply, End>)]
fn acm_format_suggest(ctx: &mut Ctx<'_, '_, Msacm32>, (handle, from, to, room, flags): (u32, u32, u32, u32, u32)) -> Result<Reply, End> {
    const API: &str = "acmFormatSuggest";
    if flags & !(SUGGEST_TAG | SUGGEST_CHANNELS | SUGGEST_RATE | SUGGEST_BITS | SUGGEST_OTHER) != 0 {
        return Ok(Reply::Return(INVALFLAG));
    }
    if from == 0 || to == 0 {
        return Ok(Reply::Return(INVALPARAM));
    }
    let state = ctx.dll();
    let driver = state.opened(handle);
    if driver.is_none() && handle != 0 && !state.opened_own.contains_key(&handle) {
        return Ok(Reply::Return(INVALHANDLE));
    }
    if driver.is_none()
        && let Some(reply) = own::suggest(ctx, API, Asked { handle, from, to, room, flags })?
    {
        return Ok(reply);
    }
    // 求めた種類が 0 なら、管理は駆動部にも元の形式にも聞かずに断る。
    if flags & SUGGEST_TAG != 0 && own::short(ctx, API, to)? == 0 {
        return Ok(Reply::Return(INVALPARAM));
    }
    let source = Source::read(ctx, API, from)?;
    load(ctx)?;
    let wish = wish(ctx, to, room, flags)?;
    let answer = if let Some(driver) = driver {
        asked(ctx, driver, &source, &wish)?
    } else {
        // 種類を決めずに PCM でない元を渡すと、管理が先に、全ての形式の入る写す先かを見る。
        if wish.tag.is_none() && source.tag() != Some(TAG_PCM) && room < Place::largest(None).max(ctx.dll().own_largest(None)).unwrap_or_default() {
            return Ok(Reply::Return(INVALPARAM));
        }
        ctx.set_last_error(WinError::SUCCESS)?;
        search(&source, &wish)
    };
    let (answer, writes) = written(answer);
    for (at, bytes) in writes {
        abi::write_bytes(ctx.process(), ctx.env(), Va::new(to.wrapping_add(at)), &bytes).or_unsupported(API, Msacm32Case::UnwritableOut)?;
    }
    Ok(Reply::Return(answer))
}
