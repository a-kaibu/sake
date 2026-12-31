//! 画面とウィンドウを切り替える関数: SetCooperativeLevel・SetDisplayMode・RestoreDisplayMode と、それらと Release が使う頼み。
//!
//! 画面の大きさとウィンドウは user32 の状態なので、[`Screenwise::Look`] で問い合わせる。手は [`Screenwise::Shift`] で一つずつ頼む。

#[cfg(test)]
mod tests;

use core::fmt::Debug;
use core::marker::PhantomData;

use sake_num::{Absent, OrAbsent as _};
use sake_save::Save;
use sake_winapi::args::{ComObject, Flags, Hwnd, Number};
use sake_winapi::error::WinError;
use sake_winapi::portable::PortableArgs;
use sake_winapi::step::{Answer, Ask, Halt, Operation, Step};

use super::{Change, Extent, HOME_BITS, Move, moves};
use crate::borrow::Surfaces;
use crate::cases::DdrawCase;
use crate::codes::{CO_E_NOTINITIALIZED, DD_OK, E_INVALIDARG, E_NOTIMPL};
use crate::device7::broken;
use crate::release::Free;
use crate::unlink::Cleanup;

/// 参照機の表示モードの表 (ddenum.golden) — 幅・高さ・深さ。全部 32 ビット。
pub const MODES: &[(u32, u32, u32)] = &[
    (640, 480, 32),
    (720, 480, 32),
    (720, 576, 32),
    (800, 600, 32),
    (1024, 768, 32),
    (1152, 864, 32),
    (1176, 664, 32),
    (1280, 720, 32),
    (1280, 768, 32),
    (1280, 800, 32),
    (1280, 960, 32),
    (1280, 1024, 32),
    (1360, 768, 32),
    (1366, 768, 32),
    (1440, 1080, 32),
    (1600, 900, 32),
    (1600, 1024, 32),
    (1600, 1200, 32),
    (1680, 1050, 32),
    (1920, 1080, 32),
    (1920, 1200, 32),
    (1920, 1440, 32),
    (2560, 1440, 32),
    (1440, 900, 32),
    (1280, 1440, 32),];

/// DDSCL_NORMAL。
pub const DDSCL_NORMAL: u32 = 0x8;
/// DDSCL_EXCLUSIVE。
pub const DDSCL_EXCLUSIVE: u32 = 0x10;
/// DDSCL_FULLSCREEN。
pub const DDSCL_FULLSCREEN: u32 = 0x1;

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
        size: Option<Extent>,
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
    pub screen: Extent,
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
        size: Option<Extent>,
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

/// IDirectDraw の SetCooperativeLevel: ウィンドウと協調レベルを覚えて DD_OK。
pub struct Cooperative;

impl Switching for Cooperative {
    type Args = (ComObject, Hwnd, Flags);
    type Kept = (u32, Hwnd, bool);

    fn check(state: Surfaces<'_>, (this, hwnd, flags): Self::Args) -> Result<Check<Self::Kept>, Halt> {
        if state.table.uninitialized(this.0) {
            return Ok(Check::Done(CO_E_NOTINITIALIZED));
        }
        // 実機: DDSCL_NORMAL と DDSCL_EXCLUSIVE | DDSCL_FULLSCREEN はどちらも受け付け、何度でも決め直せる。
        let exclusive = match flags.0 {
            DDSCL_NORMAL => false,
            flags if flags == DDSCL_EXCLUSIVE | DDSCL_FULLSCREEN => true,
            _other => return Err(Halt::Refused(DdrawCase::OtherCooperativeLevel.into())),
        };
        let window = Some(hwnd.0).filter(|window| *window != 0);
        Ok(Check::Look { window, size: None, kept: (this.0, hwnd, exclusive) })
    }

    fn switch(state: Surfaces<'_>, (this, hwnd, exclusive): Self::Kept, looked: Looked, _: &mut Vec<Free>) -> Result<Covering, Halt> {
        // 実機: DDSCL_NORMAL なら hWnd は NULL でよい (ddpal.golden)。
        if hwnd.0 != 0 && !looked.window {
            return Err(Halt::Refused(DdrawCase::NotWindow.into()));
        }
        if hwnd.0 == 0 && exclusive {
            return Err(Halt::Refused(DdrawCase::ExclusiveNullWindow.into()));
        }
        let device = state.table.directdraw_mut(this)?;
        let (was, level) = (device.exclusive, device.level.filter(|window| window.0 != 0));
        device.level = Some(hwnd);
        device.exclusive = exclusive;
        let window = Some(hwnd.0).filter(|window| *window != 0).or_else(|| level.map(|window| window.0));
        let rest = match (was, exclusive) {
            (_, true) => moves(Change::Exclusive { screen: looked.screen }),
            (true, false) => moves(Change::Normal),
            (false, false) => Vec::new(),
        };
        Ok(Covering::new(window, rest, DD_OK, Initial::Keep))
    }
}

/// 表示の層が参照している主面の参照を手放す。
fn unhold(state: &mut Surfaces<'_>, this: u32, freed: &mut Vec<Free>) -> Result<(), Halt> {
    let held = state.table.directdraw_mut(this)?.display.held.take();
    if let Some(front) = held.filter(|front| state.table.objects.contains_key(front)) {
        state.table.release(ComObject(front), 1, freed)?;
    }
    Ok(())
}

/// SetDisplayMode の引数を確かめる。
fn check_mode(state: &Surfaces<'_>, this: ComObject, (width, height, bpp): (u32, u32, u32), (refresh, flags): (Number, Flags)) -> Result<Check<(u32, u32, u32, u32)>, Halt> {
    state.table.directdraw(this.0)?;
    // 実機: flags は STANDARDVGAMODE (1) まで通り、未知のビットは E_INVALIDARG (ddmode.golden の sdm-flagx)。
    if flags.0 & !1 != 0 {
        return Ok(Check::Done(E_INVALIDARG));
    }
    if refresh.0 != 0 {
        return Err(Halt::Refused(DdrawCase::RefreshRate.into()));
    }
    // 実機: 列挙するモードに無い幅・高さ・深さは E_NOTIMPL (sdm-w0/h0/bpp0/bpp12/huge/bogus)。列挙するのは 32 ビットだけでも、8 と 16 ビットは決まる (ddfull.golden)。
    if !MODES.contains(&(width, height, 32)) || !matches!(bpp, 8 | 16 | 32) {
        return Ok(Check::Done(E_NOTIMPL));
    }
    Ok(Check::Look { window: None, size: Some(Extent { width, height }), kept: (this.0, width, height, bpp) })
}

/// 表示モードを決めて、画面を切り替える手。
fn switch_mode(mut state: Surfaces<'_>, (this, width, height, bpp): (u32, u32, u32, u32), looked: Looked, freed: &mut Vec<Free>) -> Result<Covering, Halt> {
    unhold(&mut state, this, freed)?;
    let device = state.table.directdraw_mut(this)?;
    device.display.mode = Some((width, height, bpp));
    device.display.before.get_or_insert(looked.screen);
    let (window, exclusive) = (device.level.map(|hwnd| hwnd.0), device.exclusive);
    // 実機: 16 ビットの表示モードは、最後のエラーを ERROR_ACCESS_DENIED にしてから知らせる (guest/ddwindow.golden)。
    let initial = if bpp == 16 { Initial::Denied } else { Initial::Clear };
    let change = Change::Mode { exclusive, screen: Extent { width, height }, bits: bpp };
    let rest = if looked.fits { moves(change) } else { Vec::new() };
    Ok(Covering::new(window.filter(|_| exclusive), rest, DD_OK, initial))
}

/// IDirectDraw2 からの SetDisplayMode。
///
/// # 契約
/// - 後: 列挙するモードにあれば決めて DD_OK (協調レベルは問わない)。無いモードや幅・高さ・深さの 0 は E_NOTIMPL、知らない flags は E_INVALIDARG @test(sake::guests ddmode::the_default_host_matches_windows)
pub struct Mode;

impl Switching for Mode {
    type Args = (ComObject, Number, Number, Number, Number, Flags);
    type Kept = (u32, u32, u32, u32);

    fn check(state: Surfaces<'_>, (this, width, height, bpp, refresh, flags): Self::Args) -> Result<Check<Self::Kept>, Halt> {
        check_mode(&state, this, (width.0, height.0, bpp.0), (refresh, flags))
    }

    fn switch(state: Surfaces<'_>, kept: Self::Kept, looked: Looked, freed: &mut Vec<Free>) -> Result<Covering, Halt> {
        switch_mode(state, kept, looked, freed)
    }
}

/// IDirectDraw の SetDisplayMode。リフレッシュレートと旗を受け取らない。
pub struct ModeFirst;

impl Switching for ModeFirst {
    type Args = (ComObject, Number, Number, Number);
    type Kept = (u32, u32, u32, u32);

    fn check(state: Surfaces<'_>, (this, width, height, bpp): Self::Args) -> Result<Check<Self::Kept>, Halt> {
        check_mode(&state, this, (width.0, height.0, bpp.0), (Number(0), Flags(0)))
    }

    fn switch(state: Surfaces<'_>, kept: Self::Kept, looked: Looked, freed: &mut Vec<Free>) -> Result<Covering, Halt> {
        switch_mode(state, kept, looked, freed)
    }
}

/// RestoreDisplayMode: 表示モードを参照機の既定に戻して DD_OK。
pub struct Restore;

impl Switching for Restore {
    type Args = (ComObject,);
    type Kept = u32;

    fn check(state: Surfaces<'_>, (this,): Self::Args) -> Result<Check<u32>, Halt> {
        state.table.directdraw(this.0)?;
        Ok(Check::Look { window: None, size: None, kept: this.0 })
    }

    fn switch(mut state: Surfaces<'_>, this: u32, _: Looked, freed: &mut Vec<Free>) -> Result<Covering, Halt> {
        unhold(&mut state, this, freed)?;
        let device = state.table.directdraw_mut(this)?;
        device.display.mode = None;
        let (before, window, exclusive) = (device.display.before.take(), device.level.map(|hwnd| hwnd.0), device.exclusive);
        let rest = before.into_iter().flat_map(|screen| moves(Change::Mode { exclusive, screen, bits: HOME_BITS })).collect();
        Ok(Covering::new(window.filter(|_| exclusive), rest, DD_OK, Initial::Clear))
    }
}

/// SetCooperativeLevel の行。
pub type SetCooperativeLevel = Switch<Cooperative>;
/// SetDisplayMode の行。
pub type SetDisplayMode = Switch<Mode>;
/// IDirectDraw::SetDisplayMode の行。
pub type SetDisplayModeFirst = Switch<ModeFirst>;
/// RestoreDisplayMode の行。
pub type RestoreDisplayMode = Switch<Restore>;
