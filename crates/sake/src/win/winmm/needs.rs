//! winmm が他の DLL とプロセス全体に頼むこと。winmm の処理の関数が自分の状態 ([`super::Winmm`]) と
//! プロセスの核の外へ手を伸ばすのは、ここの関数を通すときだけ (規則 ctx-needs)。

use std::rc::Rc;

use kome::{ObjectId, ThreadId};
use sake_mpeg1::Frame;

use crate::end::End;
use crate::win::ctx::Ctx;
use crate::win::user32::{Hwnd, Message, TickCount};
use crate::host::HostPath;
use crate::win::api::unsupported;
use crate::win::cases::WinmmCase;
use crate::win::kernel32::file::{Started, Unstarted};
use crate::win::kernel32::folders::{Chars, Named};
use crate::win::user32::screen;
use crate::win::{GateTarget, Reply};

use super::Winmm;

/// winmm が作るスレッドの種類。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Service {
    /// 開いた waveOut の装置ごとの通知のスレッド。
    Wave,
    /// プロセスに一つのマルチメディアの時計のスレッド。
    Timer,
    /// 動画のスレッド ([`super::mcimovie::service`])。入口は waveOut の通知のスレッドと同じで、スレッドの表が分ける。
    Movie,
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
        Service::Wave | Service::Movie => crate::win::Windows::wave_service_gate(),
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

/// 動画のファイルの関数 `api` の名前の引数 `name` を読み、kernel32 の今のディレクトリから記憶域の道筋にする。
///
/// # 契約
/// - 拒む: kernel32 の `read_path_in` の拒む名前、ゲストへ誤りを返す名前 (Windows で測っていない) なら `End`
/// - 後: 道筋。読めない名前は呼び出し元のスレッドの access violation の答え @test(sake::guests mcistop::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 名前を読む途中の kome の失敗
///
/// 篩型で絞らない: 番地はどの値でも (32 ビットの空間全体)
#[flux_rs::spec(fn(&mut Ctx<Winmm>, &str, u32) -> Result<Result<HostPath, Reply>, End>)]
pub(super) fn movie_path(ctx: &mut Ctx<'_, '_, Winmm>, api: &'static str, name: u32) -> Result<Result<HostPath, Reply>, End> {
    let at = ctx.at();
    let (win, env) = ctx.whole();
    match crate::win::kernel32::folders::read_path_in(&mut Ctx::new(win, env, at), api, name, Chars::Ansi)? {
        Named::Path(path) => Ok(Ok(path)),
        Named::Raise(reply) => Ok(Err(reply)),
        Named::Fail(_) => Err(unsupported(api, WinmmCase::UnopenableMovie)),
    }
}

/// 道筋 `path` の動画のファイル全体の読み込みを始める (kernel32 の [`read_whole`](crate::win::kernel32::file::read_whole))。
///
/// # 契約
/// - 拒む: kernel32 の `read_whole` の拒むものなら `End`
/// - 後: kernel32 の `read_whole` の答え @test(sake::guests mcistop::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 開いた後で止まる
///
/// 篩型で絞らない: 道筋はどの値でも (記憶域へ渡すだけ)
#[flux_rs::spec(fn(&mut Ctx<Winmm>, &HostPath) -> Result<Result<Started, Unstarted>, End>)]
pub(super) fn read_movie(ctx: &mut Ctx<'_, '_, Winmm>, path: &HostPath) -> Result<Result<Started, Unstarted>, End> {
    let at = ctx.at();
    let (win, env) = ctx.whole();
    crate::win::kernel32::file::read_whole(&mut Ctx::new(win, env, at), path)
}

/// ウィンドウ `target` のクライアントの幅と高さ (user32 の [`screen::client_size`])。
///
/// # 契約
/// - 拒む: ウィンドウが無ければ `None`
/// - 後: クライアントの幅と高さ @test(sake::guests mcivideo::the_default_host_matches_windows)
///
/// 篩型で絞らない: 大きさはどの値でも (読むだけ)
#[flux_rs::spec(fn(&Ctx<Winmm>, Hwnd) -> Option<(u32, u32)>)]
pub(super) fn client_size(ctx: &Ctx<'_, '_, Winmm>, target: Hwnd) -> Option<(u32, u32)> {
    screen::client_size(&ctx.view().user32, target)
}

/// `target` の子に、スレッド `owner` の映すウィンドウを作る (user32 の [`screen::open`])。
///
/// # 契約
/// - 拒む: user32 の `open` の拒むもの
/// - 後: 作ったウィンドウ @test(sake::guests mcivideo::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 作る途中で止まる
pub(super) fn open_screen(ctx: &mut Ctx<'_, '_, Winmm>, owner: ThreadId, target: Hwnd) -> Result<Hwnd, End> {
    let at = ctx.at();
    let (win, env) = ctx.whole();
    screen::open(&mut Ctx::new(win, env, at), owner, target)
}

/// 映すウィンドウに絵を描いて見せる (user32 の [`screen::show`])。
///
/// # 契約
/// - 拒む: user32 の `show` の拒むもの
/// - 後: 絵を見せた @test(sake::guests mcivideo::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 描く途中で止まる
pub(super) fn show_picture(ctx: &mut Ctx<'_, '_, Winmm>, target: Hwnd, picture: &Rc<Frame>) -> Result<(), End> {
    let at = ctx.at();
    let (win, env) = ctx.whole();
    screen::show(&mut Ctx::new(win, env, at), target, picture)
}

/// 映す先のウィンドウを隠し、MCI の成功を答える (user32 の [`screen::hide_target`])。
///
/// # 契約
/// - 拒む: user32 の `hide_target` の拒むもの
/// - 後: 映す先が隠れていて、最後のエラーは 0 で 0 @test(sake::guests mcivideo::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 送る途中で止まる
pub(super) fn hide_stage(ctx: &mut Ctx<'_, '_, Winmm>, target: Hwnd) -> Result<Reply, End> {
    let at = ctx.at();
    let (win, env) = ctx.whole();
    screen::hide_target(&mut Ctx::new(win, env, at), target)
}

/// 映す先のウィンドウを見せ、MCI の成功を答える (user32 の [`screen::show_target`])。
///
/// # 契約
/// - 拒む: user32 の `show_target` の拒むもの
/// - 後: 映す先が見える様式で、最後のエラーは 0 で 0 @test(sake::guests mcivideo::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 送る途中で止まる
pub(super) fn show_stage(ctx: &mut Ctx<'_, '_, Winmm>, target: Hwnd) -> Result<Reply, End> {
    let at = ctx.at();
    let (win, env) = ctx.whole();
    screen::show_target(&mut Ctx::new(win, env, at), target)
}

/// 映すウィンドウを壊し、MCI の成功を答える (user32 の [`screen::close`])。
///
/// # 契約
/// - 拒む: user32 の `close` の拒むもの
/// - 後: 映すウィンドウが無く、最後のエラーは 0 で 0 @test(sake::guests mcivideo::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 送る途中で止まる
pub(super) fn close_screen(ctx: &mut Ctx<'_, '_, Winmm>, target: Hwnd, shown: Hwnd) -> Result<Reply, End> {
    let at = ctx.at();
    let (win, env) = ctx.whole();
    screen::close(&mut Ctx::new(win, env, at), target, shown)
}
