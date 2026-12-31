//! IWICBitmapSource::CopyPixels。
//! ゲストの作った源に聞くこと、ゲームの流れを読むこと、源をたどって画素を作って置き場に書くことは殻で、[`Wanted`] で頼む。
//!
//! 全て Windows 実機 (guest/wicedge.golden・guest/wicbitmap.golden・guest/wicconvert.golden・guest/wicscaler.golden) で測った。
//! 拒んだときは何も書かない。

use sake_core::end::Broken;
use sake_image::{Container, Format, Rect};
use sake_save::Save;
use sake_winapi::args::{ComObject, DataLength};
use sake_winapi::guest::Va;
use sake_winapi::invoke::{Invoke, Returned};
use sake_winapi::step::{Answer, Ask, Halt, Operation, Step};

use super::{Buffer, asked, facts, framed};
use crate::answering::{Stop, given, stepped};
use crate::grid::Grid;
use crate::guestly::words_at;
pub use crate::object::calls::State;

mod converted;
mod direct;
mod guest;
mod paste;
mod scaled;
#[cfg(test)]
mod tests;

pub use converted::Run;
pub use direct::Shown;
pub use guest::{Copying, Sizing, row_len, turned_out};
pub use paste::pasted;
pub use scaled::{Reading, scaled_out};

/// 呼び出しの引数。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct Call {
    /// 源。
    pub this: u32,
    /// WICRect の番地 (NULL は絵の全体)。
    pub rect: Va,
    /// 行の幅。
    pub stride: u32,
    /// 置き場のバイト数。
    pub size: u32,
    /// 置き場。
    pub out: Va,
}

/// 殻への頼み。
#[derive(Debug, PartialEq, Eq)]
pub enum Wanted {
    /// ゲストの関数を呼ぶ。
    Call(Invoke),
    /// 中身を 0 にしたブロックを取る。
    Alloc(u32),
    /// 読んだ行を [`turned_out`] で写す。書けずに止まるときは、読みの置き場を返してから止まる。
    Turn(Copying),
    /// 向きの変換の読みの置き場を返す。
    Free(u32),
    /// 読んだ行から [`scaled_out`] で画素を作って書き、読みの置き場を返す。
    Scale {
        /// 読みの状態。
        reading: Reading,
        /// 源の答え。
        result: u32,
    },
    /// 変換器・大きさの変換・写していないビットマップなど、ほかのゲストの作った源の上の物と、ゲームの流れの絵なら、呼び出しの全体を行う。
    Elsewhere(Call),
    /// 源の矩形の画素を作って、行の幅 `stride` の置き場 `out` に書く。
    Copy {
        /// 源。
        this: u32,
        /// 源に収まる空でない矩形。
        rect: Rect,
        /// 画素の形式。
        format: Format,
        /// 行の幅。
        stride: u32,
        /// 置き場。
        out: Va,
    },
}

/// [`Wanted`] の済み方。呼び出しの全体を殻が行うときは、答えも殻が決める。
#[derive(Debug, PartialEq, Eq)]
pub enum Supplied {
    /// ほかで行う呼び出しではない。
    Own,
    /// 画素を書いた。ブロックを返した。
    Done,
    /// 呼んだ関数の戻り。
    Returned(Returned),
    /// 取ったブロック (取れなければ `None`)。
    Block(Option<u32>),
    /// 画素を作った呼び出しの答え。
    Finished(u32),
}

impl From<Invoke> for Wanted {
    fn from(invoke: Invoke) -> Self {
        Self::Call(invoke)
    }
}

impl Ask for Wanted {
    type Reply = Supplied;
}

/// 頼みが済んだ後の続き。
#[derive(Clone, Copy, Debug, Save)]
pub enum Next {
    /// 引数を確かめる。
    Check(Call),
    /// 画素を書いた。
    Copied,
    /// 源の方法の答えをそのまま返す。
    Passed,
    /// 源の大きさを聞いた。
    Sized(Sizing),
    /// 読みの置き場を取った。
    Allocated(Copying),
    /// 源の行を読んだ。
    Read(Copying),
    /// 読んだ行を写した。
    Turned(Copying),
    /// 読みの置き場を返した。
    Freed(u32),
    /// 写しのインターフェイスの前に源の形式を聞いた。
    Shown(Shown),
    /// 大きさの変換の読みの置き場を取った。
    Reserved(Reading),
    /// 大きさの変換の行の前に源の形式を聞いた。
    LineFormat(Reading),
    /// 大きさの変換の行を読んだ。
    Line(Reading),
    /// 画素を作った。
    Finished,
    /// 形式の変換器の読みの置き場を取った。
    Converting(Run),
    /// 形式の変換器の源の行を読んだ。
    Converted(Run),
}

/// 引数を物の順に確かめ、画素を頼む。
fn checked(state: &mut State<'_>, call: Call) -> Result<Step<Wanted, Next>, Stop> {
    let Call { this, rect, stride, size, out } = call;
    let found = facts(state.objects, this)?;
    given(out.get())?;
    let words = if rect.get() == 0 {
        let whole = found.size;
        [0, 0, whole.width.cast_signed(), whole.height.cast_signed()]
    } else {
        words_at(&mut state.guest, rect)?
    };
    let buffer = Buffer { stride, size };
    let Some(rect) = asked(state.objects, this, words, buffer)? else { return Ok(Step::Done(Answer::new(0))) };
    // JPEG は、置き場の終わりが番地の終わりを越える大きさだと、読みも書きもしない。
    if is_jpeg(state, this) && (Grid { at: out.get(), stride }).overruns(size) {
        return Ok(Step::Done(Answer::new(0)));
    }
    Ok(Step::Ask(Wanted::Copy { this, rect, format: found.format, stride, out }, Next::Copied))
}

/// 番地 `this` が JPEG の絵か。
fn is_jpeg(state: &State<'_>, this: u32) -> bool {
    matches!(framed(state.objects, this), Ok((decoding, _)) if decoding.file.container == Container::Jpeg)
}

/// IWICBitmapSource::CopyPixels。
pub struct CopyPixels;

impl Operation for CopyPixels {
    type Args = (ComObject, Va, DataLength, DataLength, Va);
    type State<'a> = State<'a>;
    type Ask = Wanted;
    type Next = Next;

    /// # 契約
    /// - 拒む: 矩形を読めなければ access violation
    /// - 後: ゲストの作った源の上の切り抜き・向きの変換・毎回読むビットマップは、源を呼んで写す。他は、ほかで行う呼び出しかを先に殻に聞く @test(sake::guests wicguest::the_default_host_matches_windows) @test(sake::guests wicview::the_default_host_matches_windows) @test(sake_windowscodecs_core::source::pixels::tests::the_rectangle_is_checked_before_copying)
    fn start(mut state: State<'_>, (this, rect, stride, size, out): Self::Args) -> Result<Step<Wanted, Next>, Halt> {
        let call = Call { this: this.0, rect, stride: stride.0, size: size.0, out };
        match guest::started(&mut state, call) {
            Ok(Some(step)) => Ok(step),
            Ok(None) => Ok(Step::Ask(Wanted::Elsewhere(call), Next::Check(call))),
            Err(stop) => stepped(Err(stop)),
        }
    }

    /// # 契約
    /// - 拒む: 絵の源でない物は止まる。矩形を読めなければ access violation
    /// - 後: 源の失敗、出力先の NULL の E_INVALIDARG、[`asked`] の拒みの順。他は矩形の画素を `stride` おきに書くことを頼んで S_OK @test(sake::guests wicbitmap::the_default_host_matches_windows) @test(sake::guests wicedge::the_default_host_matches_windows) @test(sake::guests wicconvert::the_default_host_matches_windows) @test(sake::guests wicscaler::the_default_host_matches_windows) @test(sake_windowscodecs_core::source::pixels::tests::the_rectangle_is_checked_before_copying)
    fn resume(mut state: State<'_>, next: Next, supplied: Supplied) -> Result<Step<Wanted, Next>, Halt> {
        match (next, supplied) {
            (Next::Check(call), Supplied::Own) => stepped(checked(&mut state, call)),
            (Next::Copied, Supplied::Done) => Ok(Step::Done(Answer::new(0))),
            (Next::Passed, Supplied::Returned(returned)) => Ok(Step::Done(Answer::new(returned.value))),
            (Next::Sized(sizing), Supplied::Returned(returned)) => stepped(guest::sized(&mut state, sizing, &returned)),
            (Next::Allocated(copying), Supplied::Block(block)) => stepped(guest::allocated(&mut state, copying, block)),
            (Next::Converting(run), Supplied::Block(block)) => stepped(converted::allocated(&mut state, run, block)),
            (Next::Converted(run), Supplied::Returned(returned)) => stepped(converted::read_back(&mut state, run, &returned)),
            (Next::Read(copying), Supplied::Returned(returned)) => stepped(guest::read_back(copying, &returned)),
            (Next::Turned(copying), Supplied::Done) => stepped(guest::turned_next(&mut state, copying)),
            (Next::Freed(value), Supplied::Done) | (Next::Finished, Supplied::Finished(value)) => Ok(Step::Done(Answer::new(value))),
            (Next::Shown(shown), Supplied::Returned(returned)) => stepped(direct::formatted(&mut state, shown, &returned)),
            (Next::Reserved(reading), Supplied::Block(block)) => stepped(scaled::reserved(&mut state, reading, block)),
            (Next::LineFormat(reading), Supplied::Returned(returned)) => stepped(scaled::line_formatted(&mut state, reading, &returned)),
            (Next::Line(reading), Supplied::Returned(returned)) => stepped(scaled::line_read(&mut state, reading, &returned)),
            _ => Err(Halt::Broken(Broken::State("CopyPixels の頼みと違う答えが届いた"))),
        }
    }
}
