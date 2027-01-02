//! user32 の標準のスクロールバーの関数にそのまま任せる平らなスクロールバーの関数。
//!
//! 版 6 と、版 5.82 で `InitializeFlatSB` を呼んでいないウィンドウは user32 の同じ名前の関数と同じ答えと最後のエラー (Windows 実機
//! guest/flatinfo.golden・guest/flatinfo6.golden)。版 5.82 の差し替えたウィンドウは平らな棒が自分の位置を持つので扱わない。

use core::marker::PhantomData;

use sake_winapi::args::{Bool32, Hwnd, Number, ScrollBar};
use sake_winapi::guest::Va;
use sake_winapi::portable::PortableArgs;
use sake_winapi::step::{Halt, Operation, Step};

use super::{Flats, Request, Told, mismatched};
use crate::cases::Comctl32Case;

/// user32 に任せる呼び出し。
#[derive(Debug, PartialEq, Eq)]
pub enum ScrollCall {
    /// `GetScrollInfo`。
    Info((Hwnd, ScrollBar, Va)),
    /// `SetScrollPos`。
    SetPos((Hwnd, ScrollBar, Number, Bool32)),
    /// `GetScrollRange`。
    Range((Hwnd, ScrollBar, Va, Va)),
    /// `SetScrollRange`。
    SetRange((Hwnd, ScrollBar, Number, Number, Bool32)),
    /// `ShowScrollBar`。
    Show((Hwnd, ScrollBar, Bool32)),
    /// `EnableScrollBar`。
    Enable((Hwnd, ScrollBar, Number)),
}

/// 任せる関数の引数と、その呼び出し。
pub trait Call {
    /// 引数。
    type Args: PortableArgs;

    /// 引数のウィンドウ。
    fn window(args: &Self::Args) -> Hwnd;

    /// user32 の呼び出し。
    fn call(args: Self::Args) -> ScrollCall;
}

/// user32 の関数 `C` に任せる関数。
pub struct Delegated<C>(PhantomData<C>);

impl<C: Call> Operation for Delegated<C> {
    type Args = C::Args;
    type State<'a> = Flats<'a>;
    type Ask = Request;
    type Next = ();

    fn start(state: Flats<'_>, args: C::Args) -> Result<Step<Request, ()>, Halt> {
        if state.installed(C::window(&args)).is_some_and(|installed| installed.active) {
            return Err(Halt::Refused(Comctl32Case::FlatInstalledScroll.into()));
        }
        Ok(Step::Ask(Request::Scroll(C::call(args)), ()))
    }

    fn resume(_: Flats<'_>, (): (), _: Told) -> Result<Step<Request, ()>, Halt> {
        Err(mismatched())
    }
}

/// 引数の型 `$args` で、先頭がウィンドウの呼び出し `$variant` の [`Call`]。
macro_rules! delegated {
    ($(#[$doc:meta])* $name:ident, $variant:ident, ($($field:ty),+), |$hwnd:pat_param| $window:expr) => {
        $(#[$doc])*
        pub struct $name;

        impl Call for $name {
            type Args = ($($field),+);

            fn window(args: &Self::Args) -> Hwnd {
                let $hwnd = args;
                $window
            }

            fn call(args: Self::Args) -> ScrollCall {
                ScrollCall::$variant(args)
            }
        }
    };
}

delegated!(
    /// `FlatSB_GetScrollInfo(ウィンドウ, バー, SCROLLINFO)`。
    GetScrollInfo, Info, (Hwnd, ScrollBar, Va), |&(hwnd, ..)| hwnd
);
delegated!(
    /// `FlatSB_SetScrollPos(ウィンドウ, バー, 位置, 描き直すか)`。
    SetScrollPos, SetPos, (Hwnd, ScrollBar, Number, Bool32), |&(hwnd, ..)| hwnd
);
delegated!(
    /// `FlatSB_GetScrollRange(ウィンドウ, バー, 最小, 最大)`。
    GetScrollRange, Range, (Hwnd, ScrollBar, Va, Va), |&(hwnd, ..)| hwnd
);
delegated!(
    /// `FlatSB_SetScrollRange(ウィンドウ, バー, 最小, 最大, 描き直すか)`。
    SetScrollRange, SetRange, (Hwnd, ScrollBar, Number, Number, Bool32), |&(hwnd, ..)| hwnd
);
delegated!(
    /// `FlatSB_ShowScrollBar(ウィンドウ, バー, 出すか)`。
    ShowScrollBar, Show, (Hwnd, ScrollBar, Bool32), |&(hwnd, ..)| hwnd
);
delegated!(
    /// `FlatSB_EnableScrollBar(ウィンドウ, バー, 矢印)`。
    EnableScrollBar, Enable, (Hwnd, ScrollBar, Number), |&(hwnd, ..)| hwnd
);
