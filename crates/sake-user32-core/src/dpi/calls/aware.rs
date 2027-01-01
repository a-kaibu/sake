//! 意識の状態を読む関数の運び: プロセスの意識が manifest で決まるので、初めての呼び出しは先に manifest の文を頼む。

use core::marker::PhantomData;

use sake_winapi::args::{Handle, Hwnd, Number};
use sake_winapi::portable::PortableArgs;
use sake_winapi::step::{Answer, Ask, Halt, Operation, Step};

use super::{View, enable_scaling, get_thread, get_window, is_aware, set_aware, set_awareness, set_process, set_thread};
use crate::dpi::manifest;

/// 実行ファイルの manifest の文を頼む。無ければ `None`。
#[derive(Debug)]
pub struct DeclaredManifest;

impl Ask for DeclaredManifest {
    type Reply = Option<String>;
}

/// 意識の状態を読む関数の一つ。
pub trait Call {
    /// 引数の組。
    type Args: PortableArgs;

    /// manifest を待つ間に覚える、引数の語。
    fn kept(args: Self::Args) -> u32;

    /// 覚えた語から引数を戻す。
    fn restored(word: u32) -> Self::Args;

    /// manifest を読んだ後の処理。
    ///
    /// # Errors
    ///
    /// その関数の止まる訳。
    fn call(view: View<'_>, args: Self::Args) -> Result<Answer, Halt>;
}

/// 関数 `C` を、manifest を読んでから呼ぶ。
///
/// # 契約
/// - 拒む: manifest の文が読めない意識を持つか、`C` の拒むものがあれば止まる
/// - 後: 初めてなら manifest の意識を覚えてから `C` の答え。二度目からは頼まずに答える @test(the_manifest_is_asked_once) @test(sake::guests dpisys::the_default_host_matches_windows) @test(sake::guests x64dpi::the_default_host_matches_windows)
pub struct Aware<C>(PhantomData<C>);

impl<C: Call + 'static> Operation for Aware<C> {
    type Args = C::Args;
    type State<'a> = View<'a>;
    type Ask = DeclaredManifest;
    type Next = u32;

    fn start(state: View<'_>, args: C::Args) -> Result<Step<DeclaredManifest, u32>, Halt> {
        if state.awareness.unread() {
            return Ok(Step::Ask(DeclaredManifest, C::kept(args)));
        }
        C::call(state, args).map(Step::Done)
    }

    fn resume(state: View<'_>, next: u32, reply: Option<String>) -> Result<Step<DeclaredManifest, u32>, Halt> {
        let declared = match reply {
            Some(text) => manifest::declared(&text)?,
            None => None,
        };
        state.awareness.declare(declared);
        C::call(state, C::restored(next)).map(Step::Done)
    }
}

/// 型 `$name` を、引数の無い関数 `$handler` にする。
macro_rules! nothing {
    ($(#[$doc:meta])* $name:ident, $handler:path) => {
        $(#[$doc])*
        pub struct $name;

        impl Call for $name {
            type Args = ();

            fn kept((): ()) -> u32 {
                0
            }

            fn restored(_: u32) {}

            fn call(view: View<'_>, args: ()) -> Result<Answer, Halt> {
                $handler(view, args)
            }
        }
    };
}

/// 型 `$name` を、引数がハンドル `$handle` 一つの関数 `$handler` にする。
macro_rules! one {
    ($(#[$doc:meta])* $name:ident, $handler:path, $handle:ident) => {
        $(#[$doc])*
        pub struct $name;

        impl Call for $name {
            type Args = ($handle,);

            fn kept((handle,): ($handle,)) -> u32 {
                handle.0
            }

            fn restored(word: u32) -> ($handle,) {
                ($handle(word),)
            }

            fn call(view: View<'_>, args: ($handle,)) -> Result<Answer, Halt> {
                $handler(view, args)
            }
        }
    };
}

nothing!(/** `GetThreadDpiAwarenessContext`。 */ GetThread, get_thread);
one!(/** `SetThreadDpiAwarenessContext`。 */ SetThread, set_thread, Handle);
one!(/** `GetWindowDpiAwarenessContext`。 */ GetWindow, get_window, Hwnd);
one!(/** `SetProcessDpiAwarenessContext`。 */ SetProcess, set_process, Handle);
nothing!(/** `SetProcessDPIAware`。 */ SetAware, set_aware);
nothing!(/** `IsProcessDPIAware`。 */ IsAware, is_aware);
one!(/** shcore の `SetProcessDpiAwareness`。 */ SetAwareness, set_awareness, Number);
one!(/** `EnableNonClientDpiScaling`。 */ EnableScaling, enable_scaling, Hwnd);
