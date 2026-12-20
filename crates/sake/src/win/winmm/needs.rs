//! winmm が他の DLL とプロセス全体に頼むこと。winmm の処理の関数が自分の状態 ([`super::Winmm`]) と
//! プロセスの核の外へ手を伸ばすのは、ここの関数を通すときだけ (規則 ctx-needs)。

use kome::{ObjectId, ThreadId};

use crate::end::End;
use crate::win::ctx::Ctx;
use crate::win::user32::{Hwnd, Message, TickCount};
use crate::win::GateTarget;

use super::Winmm;

/// winmm が作るスレッドの種類。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Service {
    /// 開いた waveOut の装置ごとの通知のスレッド。
    Wave,
    /// プロセスに一つのマルチメディアの時計のスレッド。
    Timer,
}

/// `service` の入口から始まるスレッドを引数 `parameter` で作り、そのスレッドを起こす資源 (消費する印) も作る。
///
/// # 契約
/// - 拒む: 入口を置けなければ `Unsupported`、資源かスレッドを作れなければ `Limit`
/// - 後: 作って走れるスレッドと、立っていない起こす印 @test(sake::guests mmtimer::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — スレッドを作る途中で止まる
///
/// 篩型で絞らない: 番地や語はどの値でも (ゲストのメモリを読み書きするだけ)
#[flux_rs::spec(fn(&mut Ctx<Winmm>, Service, u32) -> Result<(ThreadId, ObjectId), End>)]
pub(super) fn spawn_service(ctx: &mut Ctx<'_, '_, Winmm>, service: Service, parameter: u32) -> Result<(ThreadId, ObjectId), End> {
    let (win, env) = ctx.whole();
    let gate = match service {
        Service::Wave => crate::win::Windows::wave_service_gate(),
        Service::Timer => win.gate_address(GateTarget::TimerService).ok_or(End::Unsupported(crate::end::Unsupported::TooManyImports))?,
    };
    win.start_service(env, gate, parameter)
}

/// ウィンドウ `hwnd` があるか。
///
/// # 契約
/// - 拒む: なし
/// - 後: user32 にウィンドウ `hwnd` があれば `true`
/// - 変える: なし
pub(super) fn window_exists(ctx: &Ctx<'_, '_, Winmm>, hwnd: Hwnd) -> bool {
    ctx.view().user32.window(hwnd.0).is_some()
}

/// ウィンドウ `hwnd` の持ち主のスレッドへ、今の時刻とカーソルの位置でメッセージを積む。無いウィンドウなら何もしない。
///
/// # 契約
/// - 拒む: kome の失敗なら `End`
/// - 後: ウィンドウがあれば持ち主のスレッドの列の終わりに (`hwnd`, `message`, `wparam`, `lparam`) が積まれる
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 積む途中で止まる
///
/// 篩型で絞らない: 番地や語はどの値でも (ゲストのメモリを読み書きするだけ)
#[flux_rs::spec(fn(&mut Ctx<Winmm>, Hwnd, u32, u32, u32) -> Result<(), End>)]
pub(super) fn post_to_window(ctx: &mut Ctx<'_, '_, Winmm>, hwnd: Hwnd, message: u32, wparam: u32, lparam: u32) -> Result<(), End> {
    let (win, env) = ctx.whole();
    let Some(owner) = win.user32.window(hwnd.0).map(|window| window.thread) else { return Ok(()) };
    let time = TickCount::at(env.kernel.now());
    let pt = win.user32.desktop.cursor;
    crate::win::user32::msg::post(&mut win.user32, win.core.process, env, owner, Message { hwnd: hwnd.0, message, wparam, lparam, time, pt })
}
