//! sake の手続きのままのコントロールとダイアログ。

use crate::end::End;
use crate::win::api::Dll;
use crate::win::callback::{Arg, Then};
use crate::win::ctx::Ctx;
use crate::win::user32::seq::Send;
use crate::win::user32::{Hwnd, Role, User};
use crate::win::Reply;
use super::class::CONTROL_PROC;

/// 手続きが ControlProc の入口のままのコントロール。作れるのは [`own_control`] だけなので、これへ送るメッセージは
/// 必ず [`control_proc`](super::control_proc) が受ける (sake-lint user-default が、`send_control(`・`Send::control(` で送る番号を
/// [`control_proc`](super::control_proc) の腕と照らす)。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct OwnControl(Hwnd);

/// 種類がコントロールのウィンドウ (手続きをゲストが差し替えていてもよい)。作れるのは [`any_control`] だけ。これへ送るメッセージは、
/// ゲストの手続きが元の手続きへ渡せば [`super::control_proc`] が受ける (sake-lint own-procedures が、`Send::any_control(` で送る番号を
/// [`super::control_proc`] の腕と照らす)。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct AnyControl(Hwnd);

impl AnyControl {
    /// ウィンドウの番号。
    ///
    /// # 契約
    /// - 後: [`any_control`] が確かめたウィンドウ @test(sake::guests editchild::the_default_host_matches_windows)
    #[must_use]
    pub const fn hwnd(self) -> Hwnd {
        self.0
    }
}

/// 手続きが DefDlgProcA の入口のままのダイアログ。作れるのは [`own_dialog`] だけなので、これへ送るメッセージは
/// ダイアログの手続きの後に必ず DefDlgProcA の既定の処理 (`dialog::default`) が受ける (sake-lint user-default が、
/// `send_dialog(` で送る番号を `dialog::default` の腕と照らす)。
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

impl Send {
    /// 手続きを差し替えていてもよいコントロールへ、値の引数で、結果を使わない。
    ///
    /// # 契約
    /// - 後: 値の引数で、結果を確かめない送る段 (受けるのは今の手続き) @test(sake::guests editchild::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 番号や語はどの値でも (写すだけ)
    #[must_use]
    #[flux_rs::spec(fn(AnyControl, u32, u32, u32) -> Send)]
    pub const fn any_control(control: AnyControl, message: u32, wparam: u32, lparam: u32) -> Send {
        Send::values(control.hwnd(), message, wparam, lparam)
    }
}

/// ウィンドウ `hwnd` の種類がコントロールなら、その証 (手続きは問わない)。
///
/// # 契約
/// - 拒む: コントロールでないか無いウィンドウなら `None`
/// - 後: そのコントロール @test(sake::guests editchild::the_default_host_matches_windows)
///
/// 篩型で絞らない: 番号はどの値でも (表を引くだけ)
#[flux_rs::spec(fn(&User, Hwnd) -> Option<AnyControl>)]
pub(in crate::win::user32) fn any_control(user: &User, hwnd: Hwnd) -> Option<AnyControl> {
    user.window(hwnd.0).is_some_and(|window| matches!(window.role, Role::Control(_))).then_some(AnyControl(hwnd))
}

/// ウィンドウ `hwnd` がコントロールで、手続きが ControlProc の入口のままなら、その証。
///
/// # 契約
/// - 拒む: [`crate::win::user32::needs::api_gate`] の拒むもの
/// - 後: 在るコントロールの手続きが ControlProc の入口なら `Some`、他 (ゲストが手続きを差し替えた、コントロールでない、無い) は `None` @test(sake::guests dialog::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 入口を足した後で止まる
///
/// 篩型で絞らない: 番号はどの値でも (表を引くだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, Hwnd) -> Result<Option<OwnControl>, End>)]
pub(in crate::win::user32) fn own_control(ctx: &mut Ctx<'_, '_, User>, hwnd: Hwnd) -> Result<Option<OwnControl>, End> {
    let gate = crate::win::user32::needs::api_gate(ctx, Dll::Sake, CONTROL_PROC)?;
    let own = ctx.dll().window(hwnd.0).is_some_and(|window| matches!(window.role, Role::Control(_)) && window.proc_addr == gate);
    Ok(own.then_some(OwnControl(hwnd)))
}

/// ウィンドウ `hwnd` がダイアログで、手続きが DefDlgProcA の入口のままなら、その証。
///
/// # 契約
/// - 拒む: [`crate::win::user32::needs::api_gate`] の拒むもの
/// - 後: 在るダイアログの手続きが DefDlgProcA の入口なら `Some`、他 (ゲストが手続きを差し替えた、ダイアログでない、無い) は `None` @test(sake::guests dialog::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 入口を足した後で止まる
///
/// 篩型で絞らない: 番号はどの値でも (表を引くだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, Hwnd) -> Result<Option<OwnDialog>, End>)]
pub(in crate::win::user32) fn own_dialog(ctx: &mut Ctx<'_, '_, User>, hwnd: Hwnd) -> Result<Option<OwnDialog>, End> {
    let gate = crate::win::user32::needs::api_gate(ctx, Dll::User32, "DefDlgProcA")?;
    let own = ctx.dll().window(hwnd.0).is_some_and(|window| matches!(window.role, Role::Dialog(_)) && window.proc_addr == gate);
    Ok(own.then_some(OwnDialog(hwnd)))
}

/// ダイアログ `dialog` の手続き (DefDlgProcA の入口) を呼ぶ。
///
/// # 契約
/// - 拒む: [`crate::win::user32::api::send`] の拒むもの
/// - 後: DefDlgProcA を (hwnd, message, wparam, lparam) で呼び、戻れば `then` へ続ける答え @test(sake::guests dialog::the_default_host_matches_windows)
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: 語はどの値でも (渡すだけ)
#[flux_rs::spec(fn(&Ctx<User>, OwnDialog, u32, u32, u32, Then) -> Result<Reply, End>)]
pub(in crate::win::user32) fn send_dialog(ctx: &Ctx<'_, '_, User>, dialog: OwnDialog, message: u32, wparam: u32, lparam: u32, then: Then) -> Result<Reply, End> {
    crate::win::user32::api::send(ctx, dialog.hwnd(), message, Arg::Value(wparam), Arg::Value(lparam), then)
}
