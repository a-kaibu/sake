//! 描く先の大きさと画素の置き方を使う関数。大きさは変わりうるので、面を使う前に毎回、DC の今の様子に合わせる
//! (guest/glshare.golden)。

use core::fmt::Debug;
use core::marker::PhantomData;

use sake_gdi32_core::dc::Hgdi;
use sake_geom::Size;
use sake_save::Save;
use sake_winapi::portable::PortableArgs;
use sake_winapi::step::{Answer, Halt, Operation, Step};

use sake_core::end::Broken;

use super::calls::Wgl;
use super::surfacing::{Surfaced, Surfacing};
use crate::surface::Aim;

mod state;
pub use state::GetState;
#[cfg(test)]
mod tests;

/// 描く先に合わせてから行う関数。今の文脈が無ければ何もせず 0。
pub trait OnSurface: Debug + 'static {
    /// 引数の組。
    type Args: PortableArgs;
    /// 尋ねている間に持つ値。
    type Kept: Save + Clone + Debug + 'static;

    /// 持つ値。
    fn keep(args: Self::Args) -> Self::Kept;

    /// 合わせた後の本体。
    ///
    /// # Errors
    ///
    /// 読み書きできない番地。
    fn run(state: &mut Wgl<'_>, kept: Self::Kept) -> Result<Answer, Halt>;
}

/// [`OnSurface`] の関数。
#[derive(Debug)]
pub struct Fitted<T: OnSurface>(PhantomData<T>);

/// 合わせている途中。
#[derive(Clone, Debug, Save)]
pub struct Fitting<K> {
    /// 今の文脈を付けた DC。
    dc: u32,
    /// 画素の置き方を待っているか (そうでなければ DC の様子を待っている)。
    dressing: bool,
    /// 本体に渡す値。
    kept: K,
}

impl<T: OnSurface> Operation for Fitted<T> {
    type Args = T::Args;
    type State<'a> = Wgl<'a>;
    type Ask = Surfacing;
    type Next = Fitting<T::Kept>;

    fn start(state: Wgl<'_>, args: T::Args) -> Result<Step<Surfacing, Fitting<T::Kept>>, Halt> {
        let Some((dc, ..)) = state.driver.aimed(state.thread) else { return Ok(Step::Done(Answer::new(0))) };
        Ok(Step::Ask(Surfacing::Aim(dc), Fitting { dc: dc.0, dressing: false, kept: T::keep(args) }))
    }

    fn resume(mut state: Wgl<'_>, fitting: Fitting<T::Kept>, replied: Surfaced) -> Result<Step<Surfacing, Fitting<T::Kept>>, Halt> {
        let Some((_, target, number)) = state.driver.aimed(state.thread) else { return Ok(Step::Done(Answer::new(0))) };
        match (fitting.dressing, replied) {
            (false, Surfaced::Aim(aim)) => {
                // ウィンドウの全体の DC は文脈に付けられない (wglMakeCurrent が止める) ので、大きさを合わせる先にならない。
                if let Some(Aim::Live { size: Size { width, height }, .. }) = aim {
                    state.driver.fit(target, number, Size { width, height });
                }
                Ok(Step::Ask(Surfacing::Cells { dc: Hgdi(fitting.dc), format: number.format() }, Fitting { dressing: true, ..fitting }))
            }
            (true, Surfaced::Cells(cells)) => {
                if let Some(stage) = state.driver.stage(state.thread) {
                    stage.frame.dress(cells);
                }
                Ok(Step::Done(T::run(&mut state, fitting.kept)?))
            }
            (false | true, _) => Err(Halt::Broken(Broken::State("頼みと違う答えが返った"))),
        }
    }
}
