//! sake の手続きのままのコントロールとダイアログ。

use sake_winapi::encoding::Encoding;
use sake::end::End;
use sake::win::callback::{Arg, Then};
use sake::win::ctx::Ctx;
use crate::{Hwnd, Role, User};
use sake::win::Reply;

/// 手続きがクラスの登録のままのコントロール。作れるのは [`own_control`] だけなので、これへ送るメッセージは
/// 必ず [`control_proc`](super::control_proc) が受ける。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct OwnControl(Hwnd);

/// 手続きが DefDlgProcA の入口のままのダイアログ。作れるのは [`own_dialog`] だけなので、これへ送るメッセージは
/// ダイアログの手続きの後に必ず DefDlgProcA の既定の処理 (`dialog::default`) が受ける。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct OwnDialog(Hwnd);

impl OwnControl {
    /// ウィンドウの番号。
    ///
    /// # 契約
    /// - 後: [`own_control`] が確かめたウィンドウ @test(sake::guests dialog::the_default_host_matches_windows)
    #[must_use]
    pub const fn hwnd(self) -> Hwnd {
        self.0
    }
}

impl OwnDialog {
    /// ウィンドウの番号。
    ///
    /// # 契約
    /// - 後: [`own_dialog`] が確かめたウィンドウ @test(sake::guests dialog::the_default_host_matches_windows)
    #[must_use]
    pub const fn hwnd(self) -> Hwnd {
        self.0
    }
}

/// ウィンドウ `hwnd` がコントロールで、手続きがクラスの登録のまま ([`control_proc`](super::control_proc) に着く入口) なら、その証。
///
/// # 契約
/// - 拒む: ゲストが手続きを差し替えた、コントロールでない、無いウィンドウは `None`
/// - 後: 在るコントロールの手続きがクラスの登録のままなら `Some` @test(sake::guests dialog::the_default_host_matches_windows)
pub(crate) fn own_control(user: &User, hwnd: Hwnd) -> Option<OwnControl> {
    let window = user.window(hwnd.0).filter(|_| matches!(user.roles.of(hwnd), Role::Control(_)))?;
    let class = user.local.classes.get(&window.atom)?;
    (class.proc_addr == window.proc_addr).then_some(OwnControl(hwnd))
}

/// ウィンドウ `hwnd` がダイアログで、手続きが DefDlgProcA の入口 (W 版で作ったものは DefDlgProcW の入口) のままなら、その証。
///
/// # 契約
/// - 拒む: [`dialog_proc_gate`] の拒むもの
/// - 後: 在るダイアログの手続きが DefDlgProcA の入口なら `Some`、他 (ゲストが手続きを差し替えた、ダイアログでない、無い) は `None` @test(sake::guests dialog::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 入口を足した後で止まる
#[flux_rs::spec(fn(&mut Ctx<User>, Hwnd) -> Result<Option<OwnDialog>, End>)]
pub(crate) fn own_dialog(ctx: &mut Ctx<'_, '_, User>, hwnd: Hwnd) -> Result<Option<OwnDialog>, End> {
    let encoding = if let Role::Dialog(modal) = ctx.dll().roles.of(hwnd) { modal.encoding } else { Encoding::Ansi };
    let gate = dialog_proc_gate(ctx, encoding)?;
    let own = ctx.dll().window(hwnd.0).is_some_and(|window| matches!(ctx.dll().roles.of(hwnd), Role::Dialog(_)) && window.proc_addr == gate);
    Ok(own.then_some(OwnDialog(hwnd)))
}

/// ダイアログ `dialog` の手続きを、64 ビットの lParam のまま呼ぶ (WM_INITDIALOG の dwInitParam)。
///
/// # 契約
/// - 拒む: [`crate::api::send`] の拒むもの
/// - 後: [`send_dialog`] と同じで、lParam の値を保つ @test(sake::guests x64dlgproc::the_default_host_matches_windows)
pub(crate) fn send_dialog_exact(ctx: &mut Ctx<'_, '_, User>, dialog: OwnDialog, message: u32, wparam: u32, lparam: u64, then: Then) -> Result<Reply, End> {
    crate::api::send(ctx, dialog.hwnd(), message, Arg::Value(wparam), Arg::Exact(lparam), then)
}

/// ダイアログ `dialog` の手続き (DefDlgProcA の入口) を呼ぶ。
///
/// # 契約
/// - 拒む: [`crate::api::send`] の拒むもの
/// - 後: DefDlgProcA を (hwnd, message, wparam, lparam) で呼び、戻れば `then` へ続ける答え @test(sake::guests dialog::the_default_host_matches_windows)
pub(crate) fn send_dialog(ctx: &mut Ctx<'_, '_, User>, dialog: OwnDialog, message: u32, wparam: u32, lparam: u32, then: Then) -> Result<Reply, End> {
    crate::api::send(ctx, dialog.hwnd(), message, Arg::Value(wparam), Arg::Value(lparam), then)
}

/// ダイアログの手続き DefDlgProcA (文字種 `encoding`) の入口。
///
/// # 契約
/// - 拒む: [`sake::win::Ctx::procedure_address`] の拒むもの
/// - 後: x64 のプログラムには x64 の呼び出しを受ける入口 @test(sake::guests x64dlgproc::the_default_host_matches_windows) @test(sake::guests dialog::the_default_host_matches_windows)
pub(crate) fn dialog_proc_gate(ctx: &mut Ctx<'_, '_, User>, encoding: Encoding) -> Result<u32, End> {
    ctx.procedure_address(sake::win::api::Dll::User32, encoding.pick("DefDlgProcA", "DefDlgProcW"))
}
