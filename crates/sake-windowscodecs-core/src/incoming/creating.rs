//! ゲームの作った流れ (IStream) からのデコーダー作り。
//! 次に呼ぶ方法は [`Opening`] などが決め、ここは流れの方法の呼び出しと読みの置き場を殻に頼む。
//! 呼び出しを待つ間の状態は [`Next`] に持つので、どこで保存しても続きから動く。

use sake_core::end::Broken;
use sake_image::File;
use sake_save::Save;
use sake_winapi::guest::{Guest, Va};
use sake_winapi::invoke::{Argument, Invoke, Returned};
use sake_winapi::step::{Answer as Done, Ask as Asks, Halt, Step};

use super::markers::Markers;
use super::metadata::{Reading, Taken};
use super::onload::{Walk, Walked};
use super::scan::Stream;
use super::sniffing::Sniffing;
use super::{Answer, Ask, Next as Opened, Opening};
use crate::answering::{Stop, stepped};
use crate::cases::WindowscodecsCase;
use crate::decoder::idat::Idat;
use crate::guestly::called;
use crate::incoming::gif::animation::Animation;
use crate::refusal::Refusal;

mod heads;
#[cfg(test)]
mod tests;

use heads::Head;

/// IStream の仮想関数の表の番号。
const QUERY_INTERFACE: u32 = 0;
/// IUnknown の AddRef。
const ADD_REF: u32 = 1;
/// IUnknown の Release。
const RELEASE: u32 = 2;
/// ISequentialStream の Read。
const READ: u32 = 3;
/// IStream の Seek。
const SEEK: u32 = 5;
/// IStream の Stat。
const STAT: u32 = 12;
/// STATSTG の大きさ。
const STATSTG: usize = 72;
/// STATFLAG_NONAME。
const NO_NAME: u32 = 1;

/// 作り始める呼び出し。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Request {
    /// 流れ。
    pub stream: u32,
    /// 出力先。
    pub out: Va,
    /// WICDecodeMetadataCacheOnLoad か。
    pub on_load: bool,
}

/// 呼んだ方法の答えの受け取り方。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
enum Waiting {
    /// HRESULT だけ。
    Plain,
    /// Seek の書いた位置。
    Here,
    /// Stat の書いた STATSTG。
    Stat,
    /// Read の書いたブロックと読んだ数。
    Read {
        /// ヒープのブロック。
        block: u32,
        /// 頼んだ大きさ。
        len: u32,
    },
}

/// デコーダーを作る途中。
#[derive(Clone, Debug, Save)]
pub struct Making {
    /// 呼び順の状態。
    opening: Opening,
    /// 流れ。
    stream: u32,
    /// 出力先。
    out: Va,
    /// 待っている答えの形。
    waiting: Waiting,
    /// WICDecodeMetadataCacheOnLoad か。
    on_load: bool,
    /// 見出しを読んだ後、塊をたどっているところ。
    walking: Option<Walking>,
    /// JPEG の見出しを読んだ後、塊の読み手が項目を読んでいるところ。
    marking: Option<Markers>,
}

/// 見出しを読み終えて、塊をたどる途中。
#[derive(Clone, Debug, Save)]
struct Walking {
    /// 呼び順の状態。
    walk: Walk,
    /// 読んだ見出しの終わりの所。
    head: Head,
    /// たどり終えて、メタデータを読んでいるところ。
    reading: Option<Reading>,
}

/// 作るデコーダーの、画素を読む道具。
#[derive(Debug)]
pub enum Extra {
    /// PNG の画素の塊。
    Png(Box<Idat>),
    /// BMP。
    Bitmap,
    /// JPEG の読み具合。
    Jpeg(Box<Stream>),
    /// GIF の読み具合。
    Gif(Box<Animation>),
}

/// 読み終えた見出しから作るデコーダー。
#[derive(Debug)]
pub struct Found {
    /// 流れ。
    pub stream: u32,
    /// 出力先。
    pub out: Va,
    /// 呼ばれたときの流れの位置。
    pub base: u64,
    /// 読んだ中身。
    pub data: Vec<u8>,
    /// 読んだファイル。
    pub file: File,
    /// 画素を読む道具。
    pub extra: Extra,
}

/// 殻への頼み。
#[derive(Debug)]
pub enum Wanted {
    /// 流れの方法を呼ぶ。
    Call(Invoke),
    /// 中身を 0 にしたブロックを取る。
    Alloc(u32),
    /// 読みの置き場の先頭 `count` バイトを読んで、置き場を返す。
    Take {
        /// 置き場。
        block: u32,
        /// 読む数。
        count: u32,
    },
    /// デコーダーを探した跡を残す。
    Searched,
    /// デコーダーを作って出力先に書く。
    Hand(Box<Found>),
}

/// [`Wanted`] の済み方。
#[derive(Debug, PartialEq, Eq)]
pub enum Supplied {
    /// 呼んだ方法の戻り。
    Returned(Returned),
    /// 取ったブロック (取れなければ `None`)。
    Block(Option<u32>),
    /// 読んだバイト。
    Taken(Vec<u8>),
    /// 済んだ。
    Done,
}

impl From<Invoke> for Wanted {
    fn from(invoke: Invoke) -> Self {
        Self::Call(invoke)
    }
}

impl Asks for Wanted {
    type Reply = Supplied;
}

/// 頼みが済んだ後の続き。
#[derive(Clone, Debug, Save)]
pub enum Next {
    /// 読みの置き場を取った。
    Allocated(Box<Making>, u32),
    /// 流れの方法を呼んだ。
    Called(Box<Making>),
    /// 読みの置き場を読んだ。
    Taken(Box<Making>, u32),
    /// デコーダーを探した跡を残した。
    Refused(u32),
    /// デコーダーを作った。
    Handed,
}

/// ここで使うもの。
pub struct State<'a> {
    /// 次の名乗りの大きさ。
    pub sniffing: &'a mut Sniffing,
    /// ゲストのメモリ。
    pub guest: Guest<'a>,
}

/// 進む先。
type Stepped = Result<Step<Wanted, Next>, Stop>;

/// デコーダーを作り始める。
///
/// # Errors
///
/// 名乗りの大きさが測っていない場合と、流れの表を読めない場合は止まる。
///
/// # 契約
/// - 後: 流れの方法の呼び出し @test(sake::guests wicincoming::the_default_host_matches_windows) @test(sake_windowscodecs_core::incoming::creating::tests::the_first_call_asks_the_stream_for_an_interface)
pub fn start(mut state: State<'_>, request: Request) -> Result<Step<Wanted, Next>, Halt> {
    stepped(begun(&mut state, request))
}

/// 頼みが済んだ後。
///
/// # Errors
///
/// 測っていない答えや、続きと合わない答えは止まる。
///
/// # 契約
/// - 後: 次の頼みか、呼び出しの答え @test(sake::guests wicincoming::the_default_host_matches_windows) @test(sake_windowscodecs_core::incoming::creating::tests::a_missing_block_is_out_of_memory)
pub fn resume(mut state: State<'_>, next: Next, supplied: Supplied) -> Result<Step<Wanted, Next>, Halt> {
    match (next, supplied) {
        (Next::Allocated(making, len), Supplied::Block(block)) => stepped(allocated(&mut state, *making, len, block)),
        (Next::Called(making), Supplied::Returned(returned)) => stepped(replied(&mut state, *making, &returned)),
        (Next::Taken(making, result), Supplied::Taken(bytes)) => stepped(advanced(&mut state, *making, &Answer { result, value: 0, bytes })),
        (Next::Refused(value), Supplied::Done) => Ok(Step::Done(Done::new(value))),
        (Next::Handed, Supplied::Done) => Ok(Step::Done(Done::new(0))),
        _ => Err(Halt::Broken(Broken::State("デコーダー作りの頼みと違う答えが届いた"))),
    }
}

/// 名乗りの大きさを決めて、始めの方法を呼ぶ。
fn begun(state: &mut State<'_>, request: Request) -> Stepped {
    let sniff = state.sniffing.sniffed().ok_or(Halt::Refused(WindowscodecsCase::UnmeasuredSniff.into()))?;
    let (mut opening, ask) = Opening::new(sniff);
    if request.on_load {
        opening.load_eagerly();
    }
    let Request { stream, out, on_load } = request;
    asked(state, Making { opening, stream, out, waiting: Waiting::Plain, on_load, walking: None, marking: None }, ask)
}

/// Seek(`at`, STREAM_SEEK_SET, `out`) の引数。
fn sought(at: u64, out: Argument) -> Vec<Argument> {
    let [a, b, c, d, e, f, g, h] = at.to_le_bytes();
    vec![Argument::Value(u32::from_le_bytes([a, b, c, d])), Argument::Value(u32::from_le_bytes([e, f, g, h])), Argument::Value(0), out]
}

/// 流れの次の方法 `ask` を呼ぶ。読みは置き場を取ってから。
fn asked(state: &mut State<'_>, mut making: Making, ask: Ask) -> Stepped {
    let (slot, args, waiting) = match ask {
        Ask::Query { iid } => (QUERY_INTERFACE, vec![Argument::Block(iid.to_vec()), Argument::Block(vec![0; 4])], Waiting::Plain),
        Ask::AddRef => (ADD_REF, Vec::new(), Waiting::Plain),
        Ask::Release => (RELEASE, Vec::new(), Waiting::Plain),
        Ask::Here => (SEEK, vec![Argument::Value(0), Argument::Value(0), Argument::Value(1), Argument::Block(vec![0; 8])], Waiting::Here),
        Ask::Back { at } => (SEEK, sought(at, Argument::Value(0)), Waiting::Plain),
        Ask::Go { at } => (SEEK, sought(at, Argument::Block(vec![0; 8])), Waiting::Plain),
        Ask::Read { len } => return Ok(Step::Ask(Wanted::Alloc(len), Next::Allocated(Box::new(making), len))),
        Ask::Stat => (STAT, vec![Argument::Block(vec![0; STATSTG]), Argument::Value(NO_NAME)], Waiting::Stat),
    };
    making.waiting = waiting;
    let stream = making.stream;
    called(&mut state.guest, stream, slot, args, Next::Called(Box::new(making)))
}

/// 読みの置き場を取った後。
fn allocated(state: &mut State<'_>, mut making: Making, len: u32, block: Option<u32>) -> Stepped {
    let block = block.ok_or(Refusal::OutOfMemory)?;
    making.waiting = Waiting::Read { block, len };
    let args = vec![Argument::Value(block), Argument::Value(len), Argument::Block(vec![0; 4])];
    let stream = making.stream;
    called(&mut state.guest, stream, READ, args, Next::Called(Box::new(making)))
}

/// 流れの方法が戻った後: 答えを受け取る。
fn replied(state: &mut State<'_>, making: Making, returned: &Returned) -> Stepped {
    let broken = || Halt::Broken(Broken::State("流れに渡した場所"));
    let first = || returned.blocks.first().ok_or_else(broken);
    let quad = |bytes: &[u8], at: usize| bytes.get(at..).and_then(<[u8]>::first_chunk).map(|word| u64::from_le_bytes(*word)).ok_or_else(broken);
    let mut answer = Answer { result: returned.value, value: 0, bytes: Vec::new() };
    match making.waiting {
        Waiting::Plain => {}
        Waiting::Here => answer.value = quad(first()?, 0)?,
        Waiting::Stat => answer.value = quad(first()?, 8)?,
        Waiting::Read { block, len } => {
            let done = first()?.first_chunk().map(|word| u32::from_le_bytes(*word)).ok_or_else(broken)?;
            return Ok(Step::Ask(Wanted::Take { block, count: done.min(len) }, Next::Taken(Box::new(making), returned.value)));
        }
    }
    advanced(state, making, &answer)
}

/// 方法の答え `answer` を呼び順に渡して、次をする。
fn advanced(state: &mut State<'_>, mut making: Making, answer: &Answer) -> Stepped {
    if let Some(markers) = making.marking.take() {
        return heads::marked(state, making, markers, answer);
    }
    if let Some(walking) = making.walking.take() {
        return walked(state, making, walking, answer);
    }
    let next = making.opening.step(answer);
    // GIF の名乗りで読み手ができる。読めないファイルでも同じ。
    if making.opening.made_gif_reader() {
        *state.sniffing = state.sniffing.read();
    }
    match next {
        Opened::Ask(ask) => asked(state, making, ask),
        Opened::Opened(opened) => heads::finished(state, making, &opened),
        Opened::Bitmap(found) => heads::bitmapped(state, making, found),
        Opened::Jpeg(found) => heads::photographed(state, making, found),
        Opened::Gif { base, found } => heads::animated(state, making, base, Animation::new(found)),
        Opened::Animated { base, loaded } => heads::animated(state, making, base, Animation::loaded(*loaded)),
        Opened::Refused(refused) => Ok(Step::Ask(Wanted::Searched, Next::Refused(refused))),
        Opened::Accepted => Err(Halt::Refused(WindowscodecsCase::AcceptedInterface.into()).into()),
        Opened::Unmeasured => Err(unmeasured()),
    }
}

/// 測っていないファイル。
fn unmeasured() -> Stop {
    Halt::Refused(WindowscodecsCase::UnmeasuredFile.into()).into()
}

/// 見出しを読んだ後の、塊をたどるところ。
fn walked(state: &mut State<'_>, mut making: Making, mut walking: Walking, answer: &Answer) -> Stepped {
    let taken = match walking.reading.as_mut() {
        Some(reading) => reading.step(answer),
        None => match walking.walk.step(answer) {
            Walked::Ask(ask) => Taken::Ask(ask),
            Walked::Done => {
                // 色の種類は IHDR の中身の 10 バイト目。
                let colour = *walking.head.data.get(25).ok_or(Halt::Broken(Broken::State("一度読めた PNG の見出し")))?;
                let (reading, taken) = Reading::new(walking.walk.blocks().to_vec(), colour);
                walking.reading = Some(reading);
                taken
            }
            Walked::Unmeasured => Taken::Unmeasured,
        },
    };
    match taken {
        Taken::Ask(ask) => {
            making.walking = Some(walking);
            asked(state, making, ask)
        }
        Taken::Done => {
            let names = walking.walk.blocks().iter().map(|block| block.name);
            *state.sniffing = state.sniffing.listed(names);
            heads::made(&making, walking.head)
        }
        Taken::Failed(result) => heads::given_up(state, making, result),
        Taken::Unmeasured => Err(unmeasured()),
    }
}
