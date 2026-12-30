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
use sake_winapi::step::{Answer, Ask, Halt, Operation, Step};

use super::{Buffer, asked, facts, framed};
use crate::answering::{Stop, given, settled};
use crate::grid::Grid;
use crate::guestly::words_at;
pub use crate::object::calls::State;

#[cfg(test)]
mod tests;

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
    /// ゲストの作った源の上の物と、ゲームの流れの絵なら、呼び出しの全体を行う。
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
    /// 画素を書いた。
    Copied,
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
    /// - 後: ほかで行う呼び出しかを先に殻に聞く @test(sake_windowscodecs_core::source::pixels::tests::the_rectangle_is_checked_before_copying)
    fn start(_: State<'_>, (this, rect, stride, size, out): Self::Args) -> Result<Step<Wanted, Next>, Halt> {
        let call = Call { this: this.0, rect, stride: stride.0, size: size.0, out };
        Ok(Step::Ask(Wanted::Elsewhere(call), Next::Check(call)))
    }

    /// # 契約
    /// - 拒む: 絵の源でない物は止まる。矩形を読めなければ access violation
    /// - 後: 源の失敗、出力先の NULL の E_INVALIDARG、[`asked`] の拒みの順。他は矩形の画素を `stride` おきに書くことを頼んで S_OK @test(sake::guests wicbitmap::the_default_host_matches_windows) @test(sake::guests wicedge::the_default_host_matches_windows) @test(sake::guests wicconvert::the_default_host_matches_windows) @test(sake::guests wicscaler::the_default_host_matches_windows) @test(sake_windowscodecs_core::source::pixels::tests::the_rectangle_is_checked_before_copying)
    fn resume(mut state: State<'_>, next: Next, supplied: Supplied) -> Result<Step<Wanted, Next>, Halt> {
        match (next, supplied) {
            (Next::Check(call), Supplied::Own) => match checked(&mut state, call) {
                Ok(step) => Ok(step),
                Err(stop) => settled(Err(stop)).map(Step::Done),
            },
            (Next::Copied, Supplied::Copied) => Ok(Step::Done(Answer::new(0))),
            (Next::Check(_) | Next::Copied, Supplied::Own | Supplied::Copied) => Err(Halt::Broken(Broken::State("CopyPixels の頼みと違う答えが届いた"))),
        }
    }
}
