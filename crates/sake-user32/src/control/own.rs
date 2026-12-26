//! sake の手続きのままのコントロールとダイアログ。

use sake::end::End;
use sake::win::api::Dll;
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
///
/// 篩型で絞らない: 番号はどの値でも (表を引くだけ)
pub(crate) fn own_control(user: &User, hwnd: Hwnd) -> Option<OwnControl> {
    let window = user.window(hwnd.0).filter(|window| matches!(window.role, Role::Control(_)))?;
    let class = user.local.classes.get(&window.atom)?;
    (class.proc_addr == window.proc_addr).then_some(OwnControl(hwnd))
}

/// ウィンドウ `hwnd` がダイアログで、手続きが DefDlgProcA の入口 (W 版で作ったものは DefDlgProcW の入口) のままなら、その証。
///
/// # 契約
/// - 拒む: [`crate::needs::api_gate`] の拒むもの
/// - 後: 在るダイアログの手続きが DefDlgProcA の入口なら `Some`、他 (ゲストが手続きを差し替えた、ダイアログでない、無い) は `None` @test(sake::guests dialog::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 入口を足した後で止まる
///
/// 篩型で絞らない: 番号はどの値でも (表を引くだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, Hwnd) -> Result<Option<OwnDialog>, End>)]
pub(crate) fn own_dialog(ctx: &mut Ctx<'_, '_, User>, hwnd: Hwnd) -> Result<Option<OwnDialog>, End> {
    let wide = ctx.dll().window(hwnd.0).is_some_and(|window| matches!(window.role, Role::Dialog(modal) if modal.wide));
    let gate = crate::needs::api_gate(ctx, Dll::User32, if wide { "DefDlgProcW" } else { "DefDlgProcA" })?;
    let own = ctx.dll().window(hwnd.0).is_some_and(|window| matches!(window.role, Role::Dialog(_)) && window.proc_addr == gate);
    Ok(own.then_some(OwnDialog(hwnd)))
}

/// ダイアログ `dialog` の手続き (DefDlgProcA の入口) を呼ぶ。
///
/// # 契約
/// - 拒む: [`crate::api::send`] の拒むもの
/// - 後: DefDlgProcA を (hwnd, message, wparam, lparam) で呼び、戻れば `then` へ続ける答え @test(sake::guests dialog::the_default_host_matches_windows)
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: 語はどの値でも (渡すだけ)
pub(crate) fn send_dialog(ctx: &Ctx<'_, '_, User>, dialog: OwnDialog, message: u32, wparam: u32, lparam: u32, then: Then) -> Result<Reply, End> {
    crate::api::send(ctx, dialog.hwnd(), message, Arg::Value(wparam), Arg::Value(lparam), then)
}
