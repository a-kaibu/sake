//! WS_VISIBLE で作るウィンドウを、どの状態で見せてよいか。
//!
//! Windows 実機:
//! - guest/createvis.golden (808): 他のアプリ (sake では起こしたホストの外) が前面で活性のウィンドウが無いとき、
//!   作る列の後に前面にしない活性化 (WM_NCACTIVATE (0)) を送り、前面にならない。
//! - guest/fgchain.golden (CI): 他のプロセスに前面でない活性のウィンドウがあっても、起こされた子のプロセス (runas で上げたプロセスが
//!   CreateProcessA で起こした子) の見せ方は同じ。他のプロセスのウィンドウはメッセージを何も受けず、そのスレッドのフォーカスも変わらない。

#[cfg(kani)]
mod proofs;

use super::User;
use crate::win::ctx::Ctx;

/// 作る前の活性のウィンドウ。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Active {
    /// 無い。
    None,
    /// 他のプロセスのウィンドウで、前面でない。
    OtherBehind,
    /// 作るプロセスのウィンドウか、前面の他のプロセスのウィンドウ。
    Other,
}

/// ホストのウィンドウがフォーカスを持つか `focused` と、作る前の活性のウィンドウ `active` から、前面にせずに見せてよいか
/// (測った組か) を決める。
///
/// # 契約
/// - 後: フォーカスがあり、活性のウィンドウが無いか他のプロセスの前面でないものなら真。測っていない他の組は偽 @kani(user32_shown) @test(sake::guests createvis::the_default_host_matches_windows) @test(sake::guests fgchain::the_default_host_matches_windows)
#[flux_rs::spec(fn(focused: bool, Active) -> bool{v: v => focused})]
pub(super) const fn shown_behind(focused: bool, active: Active) -> bool {
    match active {
        Active::None | Active::OtherBehind => focused,
        Active::Other => false,
    }
}

/// 今のプロセスが WS_VISIBLE で作るウィンドウの見せ方が測った組か ([`shown_behind`])。
///
/// # 契約
/// - 後: ホストのフォーカスがあり前面へ来る途中のウィンドウが無いかと、活性のウィンドウ (無い・他のプロセスの前面でないもの・他) で決めた答え @test(sake::guests createvis::the_default_host_matches_windows) @test(sake::guests fgchain::the_default_host_matches_windows)
/// - 変える: なし
///
/// 篩型で絞らない: 整数を受け取らず返さない (状態を読むだけ)
#[flux_rs::spec(fn(&mut Ctx<User>) -> bool)]
pub(super) fn visible_shown(ctx: &mut Ctx<'_, '_, User>) -> bool {
    let activation = &ctx.dll().desktop.activation;
    let (focused, behind, active) = (activation.focused() && activation.coming().is_none(), activation.behind(), activation.active());
    let process = ctx.core().process;
    let active = match active {
        None => Active::None,
        Some(active) => {
            let thread = ctx.dll().windows.get(&active).map(|window| window.thread);
            let owner = thread.and_then(|thread| ctx.env().kernel.process_of(thread).ok());
            if behind && owner.is_some_and(|owner| owner != process) { Active::OtherBehind } else { Active::Other }
        }
    };
    shown_behind(focused, active)
}
