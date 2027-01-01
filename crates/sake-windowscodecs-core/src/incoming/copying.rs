//! ゲームの流れの絵の画素の写しと、GIF の絵の数と絵の選び方。
//! 流れを読む順は形式ごとの読み手が決め、ここは行が揃うまで流れの方法を呼んで、揃った行を置き場に書く。流れの呼び出し、読みの
//! 置き場、絵のポインタ作りは殻に頼む。呼び出しを待つ間の状態は [`Next`] に持つので、どこで保存しても続きから動く。展開した数と
//! 絵は保存せず、読んだ中身から作り直す。
//!
//! 全て Windows 実機 (guest/wicpixels.golden・guest/wicstreambmp.golden・guest/wicstreamjpg.golden・guest/wicstreamgif.golden・
//! guest/wicstjs.golden) で測った。

use sake_core::end::Broken;
use sake_image::{Container, Rect};
use sake_winapi::step::{Answer as Done, Halt, Step};

use super::asking::{Calling, Received, Waiting, allocated, asked, received};
use super::Answer;
use crate::answering::{Stop, given, stepped};
use crate::cases::WindowscodecsCase;
use crate::decoder::state::{Decoding, Tap};
use crate::guestly::words_of;
use crate::object::{Face, Object};
use crate::source::pixels::Call;
use crate::source::{Buffer, Objects, asked as checked, facts, framed};

mod bmp;
mod gif;
mod jpg;
mod png;
mod pulled;
#[cfg(test)]
mod tests;
mod types;
mod write;

pub use types::{Copying, Goal, Look, Next, State, Supplied, Wanted};

/// 進む先。
type Stepped = Result<Step<Wanted, Next>, Stop>;

/// ゲームの流れの絵か、その上の変換の CopyPixels を始める。他の物なら `None`。
///
/// # Errors
///
/// 測っていない使い方と、ゲストのメモリを読めない場合は止まる。
///
/// # 契約
/// - 後: 流れの方法の呼び出しか、呼び出しの答え。流れの絵でなければ `None` @test(sake::guests wicpixels::the_default_host_matches_windows) @test(sake_windowscodecs_core::incoming::copying::tests::other_objects_are_not_copied_from_a_stream)
pub fn start(mut state: State<'_>, call: Call) -> Result<Option<Step<Wanted, Next>>, Halt> {
    match begun(&mut state, call) {
        Ok(step) => Ok(step),
        Err(stop) => stepped(Err(stop)).map(Some),
    }
}

/// IWICBitmapDecoder の GetFrameCount と GetFrame を、ゲームの流れの GIF に尋ねる。
///
/// # Errors
///
/// 測っていない呼び順は止まる。
///
/// # 契約
/// - 後: 出力先の NULL は E_INVALIDARG、無い番目は FRAMEMISSING。ほかは答えを書いて S_OK か、流れの呼び出し @test(sake::guests wicstreamgif::the_default_host_matches_windows) @test(sake_windowscodecs_core::incoming::copying::tests::a_null_answer_place_is_refused)
pub fn look(mut state: State<'_>, look: Look) -> Result<Step<Wanted, Next>, Halt> {
    stepped(gif::looked(&mut state, look))
}

/// 頼みが済んだ後。
///
/// # Errors
///
/// 測っていない答えや、続きと合わない答えは止まる。
///
/// # 契約
/// - 後: 次の頼みか、呼び出しの答え @test(sake::guests wicpixels::the_default_host_matches_windows) @test(sake_windowscodecs_core::incoming::copying::tests::a_missing_block_is_out_of_memory)
pub fn resume(mut state: State<'_>, next: Next, supplied: Supplied) -> Result<Step<Wanted, Next>, Halt> {
    match (next, supplied) {
        (Next::Allocated(copying, len), Supplied::Block(block)) => stepped(allocated(&mut state.guest, state.word, *copying, len, block)),
        (Next::Called(copying), Supplied::Returned(returned)) => match received(copying.waiting, &returned)? {
            Received::Answer(answer) => stepped(advanced(&mut state, *copying, &answer)),
            Received::Take { block, count } => Ok(Step::Ask(Wanted::Take { block, count }, Next::Taken(copying, returned.value))),
        },
        (Next::Taken(copying, result), Supplied::Taken(bytes)) => stepped(advanced(&mut state, *copying, &Answer { result, value: 0, bytes })),
        (Next::Roomy(copying), Supplied::Done) => stepped(read(&mut state, *copying)),
        (Next::Shown, Supplied::Done) => Ok(Step::Done(Done::new(0))),
        _ => Err(Halt::Broken(Broken::State("画素の写しの頼みと違う答えが届いた"))),
    }
}

/// 手順と合わない状態で止まる。
fn broken(what: &'static str) -> Stop {
    Halt::Broken(Broken::State(what)).into()
}

/// 測っていない使い方で止まる。
fn unsupported(case: WindowscodecsCase) -> Stop {
    Halt::Refused(case.into()).into()
}

/// `this` の絵かデコーダーの、デコーダーの状態。
fn decoding_of(objects: &mut Objects, this: u32) -> Result<&mut Decoding, Stop> {
    match objects.kind_mut(this) {
        Some(Object::Decoder(decoding)) => Ok(decoding),
        _ => Err(unsupported(WindowscodecsCase::NotWicObject)),
    }
}

/// CopyPixels の引数を確かめて、写しを始める。
fn begun(state: &mut State<'_>, call: Call) -> Result<Option<Step<Wanted, Next>>, Stop> {
    let this = call.this;
    if let Some(under) = pulled::over(state.objects, this) {
        return pulled::started(state, under, call).map(Some);
    }
    let Some(Face::Frame(_)) = state.objects.face_at(this) else { return Ok(None) };
    let Some(Object::Decoder(decoding)) = state.objects.kind_ref(this) else { return Ok(None) };
    let Tap::Guest(stream) = decoding.tap else { return Ok(None) };
    let Some(rect) = argued(state, call)? else { return Ok(Some(ended(0))) };
    let decoding = decoding_of(state.objects, this)?;
    let roomy = decoding.roomy;
    decoding.roomy = true;
    if decoding.file.container == Container::Png {
        let idat = decoding.idat.as_mut().ok_or_else(|| unsupported(WindowscodecsCase::ForeignStream))?;
        if rect.y < idat.next {
            idat.restart();
        }
    }
    let copying = Copying { rect, stride: call.stride, ..Copying::at(this, stream, call.out) };
    if roomy { read(state, copying).map(Some) } else { Ok(Some(Step::Ask(Wanted::Room, Next::Roomy(Box::new(copying))))) }
}

/// CopyPixels の引数を確かめる。写さないなら `None`。
fn argued(state: &mut State<'_>, call: Call) -> Result<Option<Rect>, Stop> {
    let size = facts(state.objects, call.this)?.size;
    given(call.out.get())?;
    let words = words_of(&mut state.guest, call.rect, size)?;
    Ok(checked(state.objects, call.this, words, Buffer { stride: call.stride, size: call.size })?)
}

/// 形式ごとの読み手で読み始める。
fn read(state: &mut State<'_>, copying: Copying) -> Stepped {
    match framed(state.objects, copying.this)?.0.file.container {
        Container::Bmp => bmp::started(state, copying),
        Container::Jpeg => jpg::started(state, copying),
        Container::Gif => gif::started(state, copying),
        Container::Png => png::advanced(state, copying),
        // アイコンと TIFF はゲームの流れから開かない (開くときに止まる) ので、ここには来ない。
        Container::Ico | Container::Tiff => Err(unsupported(WindowscodecsCase::ForeignStream)),
    }
}

/// 流れの方法の答え `answer` を読み手に渡す。
fn advanced(state: &mut State<'_>, mut copying: Copying, answer: &Answer) -> Stepped {
    if copying.goal.is_some() {
        return gif::returned(state, copying, answer);
    }
    if let Some(lines) = copying.lines.take() {
        return bmp::returned(state, copying, lines, answer);
    }
    match framed(state.objects, copying.this)?.0.file.container {
        Container::Jpeg => jpg::returned(state, copying, answer),
        Container::Gif => gif::returned(state, copying, answer),
        Container::Bmp | Container::Png => png::returned(state, copying, answer),
        Container::Ico | Container::Tiff => Err(unsupported(WindowscodecsCase::ForeignStream)),
    }
}

impl Calling for Copying {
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

/// 呼び出しの答え `result` で終える。
const fn ended(result: u32) -> Step<Wanted, Next> {
    Step::Done(Done::new(result))
}
