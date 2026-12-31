//! 形式の勧め (acmFormatSuggest)。決まりは Windows 実機 (guest/acmstream.golden・guest/acmadmin.golden・guest/acmedge.golden・guest/acmforeign.golden) で測った。
//!
//! 管理は、元の形式を扱う駆動部に順に聞き、初めに勧めたものを写す。勧め方は駆動部ごとに違う ([`offer`])。

use sake_num::{Absent, OrAbsent as _};
use sake_winapi::args::{AcmHandle, DataLength, Flags};
use sake_winapi::guest::{Guest, Va};
use sake_winapi::step::{Answer, Halt, Step};

use crate::answers::{INVALFLAG, INVALHANDLE, INVALPARAM, NOERROR, NOTPOSSIBLE};
use crate::builtin::{AcmDriver, Place, every};
use crate::driven::{Call, Drive, Driven, Turn, View, answered, put};
use crate::drivers::{self, Suggestion};
use crate::format::{Codec, Fields, TAG_ALAW, TAG_GSM, TAG_IMA, TAG_MPEG, TAG_MS, TAG_PCM};
use crate::host::{Block, Offset};
use crate::reading::{shape, short};
use crate::script::Whom;
use crate::state::handles::{Handles, Pair, Pick};

mod offers;
mod searching;
use self::searching::{Source, asked, search, wish};
#[cfg(kani)]
mod proofs;
#[cfg(test)]
mod tests;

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

/// acmFormatSuggest の引数。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Question {
    /// HACMDRIVER。
    handle: u32,
    /// 元の形式。
    from: u32,
    /// 写す先とバイト数。
    to: u32,
    room: u32,
    /// fdwSuggest。
    flags: u32,
}

/// アプリが足した駆動部と並んで聞かれる、Windows に入っている駆動部の答え。元の種類 `source` と求めた種類 `wished` の両方を扱う駆動部が無ければ `None`。
fn beside(guest: &mut Guest<'_>, question: Question, source: u32, wished: Option<u32>) -> Result<Option<Written>, Halt> {
    let both = every().into_iter().any(|(_, driver)| driver.size(Some(source)).is_some() && (wished.is_none() || driver.size(wished).is_some()));
    if !both {
        return Ok(None);
    }
    let source = Source::read(guest, Va::new(question.from))?;
    let mut wish = wish(guest, Va::new(question.to), question.room, question.flags)?;
    wish.tag = wished.and_then(|tag| u16::try_from(tag).ok());
    Ok(Some(written(search(&source, &wish))))
}

/// acmFormatSuggest。
///
/// # 契約
/// - 後: 知らない旗は MMSYSERR_INVALFLAG、NULL の形式は MMSYSERR_INVALPARAM、開いていない HACMDRIVER は MMSYSERR_INVALHANDLE、種類を 0 に決めるか、種類を決めずに、開いた駆動部か、駆動部を決めなければ PCM でない元の、最も大きい形式に足りない写す先は MMSYSERR_INVALPARAM (どれも最後のエラーは変えない)。足した駆動部が関われば聞く手順を頼み、他は勧めがあれば写して MMSYSERR_NOERROR、無ければ断るまでに駆動部が書いた欄だけを写す。扱わない元の形式と、読めないか書けない形式は扱わない @test(prop_the_suggestion_answers_for_any_arguments) @test(sake::guests acmstream::the_default_host_matches_windows) @test(sake::guests acmadmin::the_default_host_matches_windows) @test(sake::guests acmedge::the_default_host_matches_windows) @test(sake::guests acmforeign::the_default_host_matches_windows) @test(sake::guests acmuser::the_default_host_matches_windows)
pub type Suggest = Driven<SuggestCall>;

/// [`Suggest`] の中身。
pub enum SuggestCall {}

impl Call for SuggestCall {
    type State<'a> = View<'a>;
    type Args = (AcmHandle, Va, Va, DataLength, Flags);

    fn start(mut view: View<'_>, (handle, from, to, room, flags): Self::Args) -> Result<Turn, Halt> {
        if flags.0 & !(SUGGEST_TAG | SUGGEST_CHANNELS | SUGGEST_RATE | SUGGEST_BITS | SUGGEST_OTHER) != 0 {
            return Ok(Step::Done(Answer::new(INVALFLAG)));
        }
        if from.get() == 0 || to.get() == 0 {
            return Ok(Step::Done(Answer::new(INVALPARAM)));
        }
        let driver = view.handles.opened(handle.0);
        if driver.is_none() && handle.0 != 0 && !view.handles.opened_own.contains_key(&handle.0) {
            return Ok(Step::Done(Answer::new(INVALHANDLE)));
        }
        let question = Question { handle: handle.0, from: from.get(), to: to.get(), room: room.0, flags: flags.0 };
        if driver.is_none()
            && let Some(turn) = own(&mut view.guest, view.handles, question)?
        {
            return Ok(turn);
        }
        built_in(view, driver, question)
    }
}

/// 足した駆動部が関わらないときの答え。
fn built_in(mut view: View<'_>, driver: Option<&AcmDriver>, Question { from, to, room, flags, .. }: Question) -> Result<Turn, Halt> {
    let (from, to) = (Va::new(from), Va::new(to));
    // 求めた種類が 0 なら、管理は駆動部にも元の形式にも聞かずに断る。
    if flags & SUGGEST_TAG != 0 && short(&mut view.guest, to)? == 0 {
        return Ok(Step::Done(Answer::new(INVALPARAM)));
    }
    let source = Source::read(&mut view.guest, from)?;
    let mut clears = !std::mem::replace(&mut view.handles.loaded, true);
    let wish = wish(&mut view.guest, to, room, flags)?;
    let answer = if let Some(driver) = driver {
        let (answer, used) = asked(driver, &source, &wish);
        clears |= used;
        answer
    } else {
        // 種類を決めずに PCM でない元を渡すと、管理が先に、全ての形式の入る写す先かを見る。
        if wish.tag.is_none() && source.tag() != Some(TAG_PCM) && room < Place::largest(None).max(view.handles.own_largest(None)).absent_default(Absent::Empty) {
            return Ok(Step::Done(answered(clears, INVALPARAM)));
        }
        clears = true;
        search(&source, &wish)
    };
    let (answer, writes) = written(answer);
    for (at, bytes) in writes {
        put(&mut view.guest, Va::new(Block(to.get()).field(Offset(at))), &bytes)?;
    }
    Ok(Step::Done(answered(clears, answer)))
}

/// 足した駆動部が関わるときの一手。開いた駆動部を決めず、扱う足した駆動部も無ければ `None`。
///
/// PCM の元の種類を決めない問いは PCM を求めるものとして始める。
fn own(guest: &mut Guest<'_>, handles: &Handles, question: Question) -> Result<Option<Turn>, Halt> {
    let Question { handle, from, to, room, flags } = question;
    if handles.added.is_empty() {
        return Ok(None);
    }
    let (source, given) = shape(guest, Va::new(from))?;
    let wished = if flags & SUGGEST_TAG == 0 { None } else { Some(short(guest, Va::new(to))?) };
    let ask = |asked: Suggestion| Some(Step::Ask(Drive(drivers::Operation::Suggest(asked)), ()));
    if handle != 0 {
        let Some(whom) = handles.own_opened(handle) else { return Ok(None) };
        let open = handles.opened_own.get(&handle).map(|open| open.whom).absent(Absent::NotFound, whom);
        let Some(size) = handles.own_named(handle).and_then(|added| added.size(wished)) else { return Ok(Some(Step::Done(Answer::new(NOTPOSSIBLE)))) };
        if wished.is_none() && room < size {
            return Ok(Some(Step::Done(Answer::new(INVALPARAM))));
        }
        let sizer = wished.map(|tag| (whom, tag));
        return Ok(ask(Suggestion { from, given, to, room, flags, sizer, before: vec![open], built_in: None, after: Vec::new(), searching: false, implied: false }));
    }
    let implied = wished.is_none() && source == u32::from(TAG_PCM);
    let (wished, flags) = if implied { (Some(source), flags | SUGGEST_TAG) } else { (wished, flags) };
    let whoms = |global: bool| -> Vec<Whom> { handles.both(global, Pair { from: source, to: wished }).into_iter().map(|(_, whom)| whom).collect() };
    let (before, after) = (whoms(false), whoms(true));
    if before.is_empty() && after.is_empty() {
        return Ok(None);
    }
    let sizer = wished.and_then(|tag| match handles.describer(tag) {
        Pick::Own(whom) => Some((whom, tag)),
        Pick::Other => None,
    });
    if wished.is_none() && room < Place::largest(None).max(handles.own_largest(None)).absent_default(Absent::Empty) {
        return Ok(Some(Step::Done(Answer::new(INVALPARAM))));
    }
    let built_in = beside(guest, Question { handle, from, to, room, flags }, source, wished)?;
    Ok(ask(Suggestion { from, given, to, room, flags, sizer, before, built_in, after, searching: true, implied }))
}
