//! 開いた動画の装置への命令の構造体を読み、答える。

use sake_winmm_core::movie::motion::Replay;
use sake_winmm_core::command::{Message, movie::{MovieCommand, movie_command}};
use sake::win::step::{Guest, ended};
use super::super::mci::fail;
use sake::end::End;
use sake::win::api::unsupported;
use crate::cases::WinmmCase;
use sake::win::ctx::Ctx;
use sake::win::error::WinError;
use sake::run::Speakers;
use sake::win::args::Hwnd;
use sake::win::{Reply, state};
use super::super::needs::{self};
use super::super::Winmm;
use sake_winmm_core::code::Code;
use super::super::mciparams;
use sake_winapi::portable::MciParamsAt;
use super::*;

/// 開いているか閉じた動画の装置 `id` への構造体の命令 (mciSendCommandA)。
///
/// # 契約
/// - 前: `id` は開いているか最後に閉じた動画の装置の番号 @caller
/// - 拒む: [`movie_command`] の拒むものと、各々の命令の拒むものは `End`
/// - 後: 開いている装置への命令は各々の答え。閉じた装置の番号への MCI_CLOSE は MCIERR_INVALID_DEVICE_ID で、MCI_STOP は 0x112 (どれも最後のエラーは変えない) @test(sake::guests mcistop::the_default_host_matches_windows) @test(sake::guests mcivideo::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 各々の命令の失敗
pub(crate) fn command(ctx: &mut Ctx<'_, '_, Winmm>, id: u32, message: Message, param: MciParamsAt) -> Result<Reply, End> {
    if ctx.dll().movies.player.as_ref().is_none_or(|player| player.id != id) {
        return match message.number {
            MCI_STOP => Ok(Reply::Return(CLOSED_DEVICE)),
            MCI_CLOSE => Ok(Reply::Return(Code::InvalidDeviceId.word())),
            _ => Err(unsupported(API, WinmmCase::UnmeasuredMciDevice)),
        };
    }
    let process = ctx.process();
    let mut guest = Guest::new(ctx.env(), process);
    let asked = movie_command(&mut guest, mciparams::places(param), message).map_err(|halt| ended(API, halt))?;
    match asked {
        Err(code) => fail(ctx, code),
        Ok(MovieCommand::Close) => close(ctx),
        Ok(MovieCommand::Play { asked, callback }) => play(ctx, asked, callback),
        Ok(MovieCommand::Stop { notify }) => stop(ctx, notify),
        Ok(MovieCommand::Status(item)) => status(ctx, item, param),
        Ok(MovieCommand::SetFormat { format, notify }) => set_format(ctx, format, notify),
        Ok(MovieCommand::Capability(item)) => capabilities(ctx, item, param),
        Ok(MovieCommand::Where) => place(ctx, param),
        Ok(MovieCommand::Pause { notify }) => pause(ctx, notify),
        Ok(MovieCommand::Resume { notify }) => resume(ctx, notify),
        Ok(MovieCommand::Window(target)) => aim(ctx, target),
        Ok(MovieCommand::Put(rectangle)) => put(ctx, rectangle),
    }
}

/// 開いている動画の装置。
///
/// # 契約
/// - 拒む: 装置が無ければ内部の不変条件の違反
/// - 後: 開いている装置 @test(sake::guests mcistop::the_default_host_matches_windows)
pub(super) fn player(movies: &mut Movies) -> Result<&mut Device, End> {
    movies.player.as_mut().ok_or(state("動画の装置が無い"))
}

/// MCI_WINDOW: 映すウィンドウを決め、その子に VideoRenderer のウィンドウを作り、渡されたウィンドウを隠す。
///
/// # 契約
/// - 拒む: 二度目の指定、動画と違う大きさのウィンドウは `Unsupported`。スレッドかウィンドウを作れなければ `Limit`
/// - 後: 渡されたウィンドウのクライアントを覆う子が出来て、最後のエラーは 0 で 0 @test(sake::guests mcivideo::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — スレッドを作った後で止まる
pub(super) fn aim(ctx: &mut Ctx<'_, '_, Winmm>, target: Hwnd) -> Result<Reply, End> {
    let player = player(&mut ctx.dll_mut().movies)?;
    if player.stage.is_some() {
        return Err(unsupported(API, WinmmCase::SecondMovieWindow));
    }
    let size = player.movie.size();
    if needs::client_size(ctx, target) != Some((u32::from(size.width()), u32::from(size.height()))) {
        return Err(unsupported(API, WinmmCase::ScaledMovie));
    }
    let (thread, _) = service_thread(ctx)?;
    let screen = needs::open_screen(ctx, thread, target)?;
    self::player(&mut ctx.dll_mut().movies)?.stage = Some(Stage { target, screen });
    needs::hide_stage(ctx, target)
}

/// MCI_PUT: 動画を置く長方形を決める。
///
/// # 契約
/// - 拒む: 映すウィンドウの無い装置、動画の大きさと違う長方形は `Unsupported`
/// - 後: 映すウィンドウの全体なら、最後のエラーは 0 で 0 @test(sake::guests mcivideo::the_default_host_matches_windows)
pub(super) fn put(ctx: &mut Ctx<'_, '_, Winmm>, rectangle: [u32; 4]) -> Result<Reply, End> {
    let player = player(&mut ctx.dll_mut().movies)?;
    let size = player.movie.size();
    if player.stage.is_none() || rectangle != [0, 0, u32::from(size.width()), u32::from(size.height())] {
        return Err(unsupported(API, WinmmCase::ScaledMovie));
    }
    succeed(ctx, WinError::SUCCESS)
}

/// MCI_PLAY: 今の所 (MCI_FROM なら頭) から再生を始め、渡されたウィンドウを見せる。
///
/// # 契約
/// - 拒む: 映すウィンドウの無い装置は `Unsupported`
/// - 後: 待っていた知らせを中断として届け、今から再生が進む。MCI_NOTIFY なら終わりに知らせる。最後のエラーは 0 で 0 @test(sake::guests mcistop::the_default_host_matches_windows) @test(sake::guests mcivideo::the_default_host_matches_windows)
pub(super) fn play(ctx: &mut Ctx<'_, '_, Winmm>, asked: Replay, callback: Hwnd) -> Result<Reply, End> {
    advance(ctx)?;
    operate(ctx, |device, _, effects| device.replay(asked, callback, effects))?;
    let stage = proceed(ctx)?;
    needs::show_stage(ctx, stage.target)
}

/// 今の所から再生を進め、音の流れを開いて、映すウィンドウを返す。
///
/// # 契約
/// - 拒む: 映すウィンドウの無い装置は `Unsupported`
fn proceed(ctx: &mut Ctx<'_, '_, Winmm>) -> Result<Stage, End> {
    let audible = ctx.core().speakers == Speakers::Virtual;
    operate(ctx, |device, now, effects| device.proceed(now, audible, effects))?.ok_or(unsupported(API, WinmmCase::MovieWithoutWindow))
}

/// MCI_PAUSE と MCI_RESUME の知らせ。求めていれば、待っている知らせを置き換えて、終えたことを直ちに届ける。
pub(super) fn answered_at_once(ctx: &mut Ctx<'_, '_, Winmm>, notify: Option<Hwnd>) -> Result<(), End> {
    let Some(window) = notify else { return Ok(()) };
    operate(ctx, |device, _, effects| device.answer_at_once(window, effects))
}

/// MCI_PAUSE: 今の所で一時停止する。
///
/// # 契約
/// - 後: どの状態からでも一時停止になり、最後のエラーは 0 で 0。MCI_NOTIFY なら直ちに知らせる @test(sake::guests mcipause::the_default_host_matches_windows)
pub(super) fn pause(ctx: &mut Ctx<'_, '_, Winmm>, notify: Option<Hwnd>) -> Result<Reply, End> {
    advance(ctx)?;
    operate(ctx, Device::pause)?;
    answered_at_once(ctx, notify)?;
    succeed(ctx, WinError::SUCCESS)
}

/// MCI_RESUME: 止まった所から進める。
///
/// # 契約
/// - 拒む: 映すウィンドウの無い装置は `Unsupported`
/// - 後: 今の所から再生が進み、最後のエラーは 0 で 0。MCI_NOTIFY なら直ちに知らせる @test(sake::guests mcipause::the_default_host_matches_windows)
pub(super) fn resume(ctx: &mut Ctx<'_, '_, Winmm>, notify: Option<Hwnd>) -> Result<Reply, End> {
    advance(ctx)?;
    let stage = proceed(ctx)?;
    answered_at_once(ctx, notify)?;
    needs::show_stage(ctx, stage.target)
}

/// MCI_STOP: 今の所で止める。
///
/// # 契約
/// - 後: 待っていた知らせを中断として届け、MCI_NOTIFY ならその後で終わりを知らせる。最後のエラーは、進んでいたなら ERROR_SXS_KEY_NOT_FOUND、止まっていたなら 0 で、0 @test(sake::guests mcistop::the_default_host_matches_windows)
pub(super) fn stop(ctx: &mut Ctx<'_, '_, Winmm>, notify: Option<Hwnd>) -> Result<Reply, End> {
    advance(ctx)?;
    let moving = operate(ctx, |device, now, effects| device.stop(notify, now, effects))?;
    succeed(ctx, if moving { WinError::SXS_KEY_NOT_FOUND } else { WinError::SUCCESS })
}

/// MCI_CLOSE: 装置を閉じる。
///
/// # 契約
/// - 拒む: 映すウィンドウを壊せなければ `End`
/// - 後: 待っていた知らせを中断として届け、映すウィンドウを壊し、装置が無くなる。最後のエラーは 0 で 0 @test(sake::guests mcistop::the_default_host_matches_windows) @test(sake::guests mcivideo::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 装置を外した後で止まる
pub(super) fn close(ctx: &mut Ctx<'_, '_, Winmm>) -> Result<Reply, End> {
    advance(ctx)?;
    operate(ctx, |device, _, effects| device.release_notice(Notice::Aborted, effects))?;
    operate(ctx, |device, _, effects| device.silence(effects))?;
    let movies = &mut ctx.dll_mut().movies;
    let player = movies.player.take().ok_or(state("動画の装置が無い"))?;
    movies.closed = Some(player.id);
    match player.stage {
        Some(stage) => needs::close_screen(ctx, stage.target, stage.screen),
        None => succeed(ctx, WinError::SUCCESS),
    }
}
