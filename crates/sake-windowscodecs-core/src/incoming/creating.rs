//! ゲームの作った流れ (IStream) からのデコーダー作り。
//! 次に呼ぶ方法は [`Opening`] などが決め、ここは流れの方法の呼び出しと読みの置き場を殻に頼む。
//! 呼び出しを待つ間の状態は [`Next`] に持つので、どこで保存しても続きから動く。

use sake_core::end::Broken;
use sake_winapi::invoke::Returned;
use sake_winapi::step::{Answer as Done, Halt, Step};

use super::asking::{Calling, Received, Waiting, allocated, asked, received};
use super::markers::Markers;
use super::metadata::{Reading, Taken};
use super::onload::{Walk, Walked};
use super::scan::Stream;
use super::sniffing::Sniffing;
use super::{Answer, Next as Opened, Opening};
use crate::answering::{Stop, stepped};
use crate::cases::WindowscodecsCase;
use crate::decoder::idat::Idat;
use crate::incoming::gif::animation::Animation;

mod heads;
#[cfg(test)]
mod tests;
mod types;

pub use types::{Extra, Found, Making, Next, Request, State, Supplied, Wanted};
use types::Walking;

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
        (Next::Allocated(making, len), Supplied::Block(block)) => stepped(allocated(&mut state.guest, state.word, *making, len, block)),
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
    asked(&mut state.guest, state.word, Making { opening, stream, out, waiting: Waiting::Plain, on_load, walking: None, marking: None }, ask)
}

impl Calling for Making {
    type Wanted = Wanted;
    type Next = Next;

    fn stream(&self) -> u32 {
        self.stream
    }

    fn expect(&mut self, waiting: Waiting) {
        self.waiting = waiting;
    }

    fn called(self) -> Next {
        Next::Called(Box::new(self))
    }

    fn reserved(self, len: u32) -> (Wanted, Next) {
        (Wanted::Alloc(len), Next::Allocated(Box::new(self), len))
    }
}

/// 流れの方法が戻った後: 答えを受け取る。
fn replied(state: &mut State<'_>, making: Making, returned: &Returned) -> Stepped {
    match received(making.waiting, returned)? {
        Received::Answer(answer) => advanced(state, making, &answer),
        Received::Take { block, count } => Ok(Step::Ask(Wanted::Take { block, count }, Next::Taken(Box::new(making), returned.value))),
    }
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
        Opened::Ask(ask) => asked(&mut state.guest, state.word, making, ask),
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
            asked(&mut state.guest, state.word, making, ask)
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
