//! 画面とウィンドウを切り替える関数: SetCooperativeLevel・SetDisplayMode・RestoreDisplayMode と、それらと Release が使う頼み。
//!
//! 画面の大きさとウィンドウは user32 の状態なので、[`Screenwise::Look`] で問い合わせる。手は [`Screenwise::Shift`] で一つずつ頼む。

pub mod handlers;
#[cfg(test)]
mod tests;

use sake_raster::geom::Size;
use core::fmt::Debug;
use core::marker::PhantomData;

use sake_num::{Absent, OrAbsent as _};
use sake_save::Save;
use sake_winapi::error::WinError;
use sake_winapi::portable::PortableArgs;
use sake_winapi::step::{Answer, Ask, Halt, Operation, Step};

use super::Move;
use crate::borrow::Surfaces;
use crate::device7::broken;
use crate::release::Free;
use crate::unlink::Cleanup;

/// 画面かウィンドウへの手を一つ行う。ウィンドウへの手は、ウィンドウが無いか見えなければ飛ばす。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Shift {
    /// 協調レベルのウィンドウ。
    pub window: Option<u32>,
    /// 手。
    pub step: Move,
    /// 手の前に書く最後のエラー。
    pub before: Option<WinError>,
}

/// 順に頼むもの。
#[derive(Debug, PartialEq, Eq)]
pub enum Screenwise {
    /// 画面の大きさと、ウィンドウがあるかと、大きさ `size` の画面がとれるかを問う。
    Look {
        /// 問うウィンドウ。
        window: Option<u32>,
        /// 切り替える先の大きさ。
        size: Option<Size<u32>>,
    },
    /// 表から外したものを返す。
    Free(Cleanup),
    /// 手を一つ行う。
    Shift(Shift),
}

/// 頼みの答え。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Told {
    /// 返し終えた。
    Freed,
    /// 手を行ったか。
    Shifted(bool),
    /// 問いの答え。
    Looked(Looked),
}

/// 画面とウィンドウの様子。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Looked {
    /// 今の画面の大きさ。
    pub screen: Size<u32>,
    /// 問うたウィンドウがあるか。
    pub window: bool,
    /// 切り替える先の大きさの画面がとれるか。
    pub fits: bool,
}

impl Ask for Screenwise {
    type Reply = Told;
}

/// 手を始める前の最後のエラー。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub enum Initial {
    /// 書かない。
    Keep,
    /// 0 にする。
    Clear,
    /// ERROR_ACCESS_DENIED にする。
    Denied,
}

impl Initial {
    /// 書く最後のエラー。
    #[must_use]
    pub const fn error(self) -> Option<WinError> {
        match self {
            Self::Keep => None,
            Self::Clear => Some(WinError::SUCCESS),
            Self::Denied => Some(WinError::ACCESS_DENIED),
        }
    }
}

/// 切り替えの残り。
#[derive(Clone, Debug, PartialEq, Eq, Save)]
pub struct Covering {
    /// 協調レベルのウィンドウ。無ければ画面の手だけを行う。
    pub window: Option<u32>,
    /// 残りの手。
    pub rest: Vec<Move>,
    /// 全て終えたときの答え。
    pub result: u32,
    /// 手の前の最後のエラー。
    pub initial: Initial,
    /// 手を一つでも頼んだか。
    pub asked: bool,
    /// 手を一つでも行ったか。
    pub moved: bool,
}

impl Covering {
    /// まだ手を頼んでいない切り替え。
    #[must_use]
    pub const fn new(window: Option<u32>, rest: Vec<Move>, result: u32, initial: Initial) -> Self {
        Self { window, rest, result, initial, asked: false, moved: false }
    }

    /// 次の手。残りが無ければ答え。
    ///
    /// 実機: 切り替えた呼び出しの後の最後のエラーは 0。画面を戻す Release と表示モードの関数は、知らせを送る前にも決まった値を書く
    /// (guest/ddwindow.golden)。
    pub fn advance<N>(mut self, kept: impl FnOnce(Self) -> N) -> Step<Screenwise, N> {
        if self.rest.is_empty() {
            let error = if self.moved { Some(WinError::SUCCESS) } else { self.initial.error() };
            let answer = error.map(|error| Answer::fail(error, self.result));
            return Step::Done(answer.absent(Absent::Unset, Answer::new(self.result)));
        }
        let step = self.rest.remove(0);
        let before = self.initial.error().filter(|_| !self.asked);
        self.asked = true;
        Step::Ask(Screenwise::Shift(Shift { window: self.window, step, before }), kept(self))
    }

    /// 返すものがあれば先に返してから、手を進める。
    pub fn begin<N>(self, freed: Vec<Free>, kept: impl FnOnce(Self) -> N) -> Step<Screenwise, N> {
        if freed.is_empty() { self.advance(kept) } else { Step::Ask(Screenwise::Free(Cleanup(freed)), kept(self)) }
    }

    /// 頼みの答え `told` を受けて、手を進める。
    ///
    /// # Errors
    ///
    /// 手を頼んでいるのに問いの答えが届けば内部の誤り。
    pub fn resumed<N>(mut self, told: Told, kept: impl FnOnce(Self) -> N) -> Result<Step<Screenwise, N>, Halt> {
        match told {
            Told::Freed => {}
            Told::Shifted(moved) => self.moved |= moved,
            Told::Looked(_) => return Err(broken("手の続きに問いの答えが届いた")),
        }
        Ok(self.advance(kept))
    }
}

/// 切り替える関数の始め。
#[derive(Debug)]
pub enum Check<K> {
    /// 切り替えずに、この値を返す。
    Done(u32),
    /// 画面とウィンドウを問うてから、`K` を使って切り替える。
    Look {
        /// 問うウィンドウ。
        window: Option<u32>,
        /// 切り替える先の大きさ。
        size: Option<Size<u32>>,
        /// 持ち越すもの。
        kept: K,
    },
}

/// 画面とウィンドウを切り替える関数の、問う前と後の手。
pub trait Switching {
    /// 引数の組。
    type Args: PortableArgs;
    /// 問う間に持つもの。
    type Kept: Save + Clone + Debug + 'static;

    /// 引数を確かめる。
    ///
    /// # Errors
    ///
    /// 答えずに止まる訳。
    fn check(state: Surfaces<'_>, args: Self::Args) -> Result<Check<Self::Kept>, Halt>;

    /// 表を変えて、行う手を返す。返すものは `freed` へ積む。
    ///
    /// # Errors
    ///
    /// 答えずに止まる訳。
    fn switch(state: Surfaces<'_>, kept: Self::Kept, looked: Looked, freed: &mut Vec<Free>) -> Result<Covering, Halt>;
}

/// 頼みを待つ間に持つもの。
#[derive(Clone, Debug, PartialEq, Eq, Save)]
pub enum Pending<K> {
    /// 問いを待つ。
    Looking(K),
    /// 手を待つ。
    Covering(Covering),
}

/// [`Switching`] を [`Operation`] にする。
pub struct Switch<T>(PhantomData<T>);

impl<T: Switching> Operation for Switch<T> {
    type Args = T::Args;
    type State<'a> = Surfaces<'a>;
    type Ask = Screenwise;
    type Next = Pending<T::Kept>;

    fn start(state: Surfaces<'_>, args: T::Args) -> Result<Step<Screenwise, Pending<T::Kept>>, Halt> {
        Ok(match T::check(state, args)? {
            Check::Done(value) => Step::Done(Answer::new(value)),
            Check::Look { window, size, kept } => Step::Ask(Screenwise::Look { window, size }, Pending::Looking(kept)),
        })
    }

    fn resume(state: Surfaces<'_>, pending: Pending<T::Kept>, told: Told) -> Result<Step<Screenwise, Pending<T::Kept>>, Halt> {
        match (pending, told) {
            (Pending::Looking(kept), Told::Looked(looked)) => {
                let mut freed = Vec::new();
                let covering = T::switch(state, kept, looked, &mut freed)?;
                Ok(covering.begin(freed, Pending::Covering))
            }
            (Pending::Looking(_), Told::Freed | Told::Shifted(_)) => Err(broken("問いの続きに別の答えが届いた")),
            (Pending::Covering(covering), told) => covering.resumed(told, Pending::Covering),
        }
    }
}
