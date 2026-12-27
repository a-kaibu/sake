//! 開いた動画の装置への命令の構造体を読み、答える。

use sake_winmm_core::movie::motion::{Motion, Replay, Waiting};
use kome::Duration;
use sake::end::End;
use sake::host::{Output, Sound};
use sake::win::api::unsupported;
use crate::cases::WinmmCase;
use sake::win::ctx::Ctx;
use sake::win::error::WinError;
use sake::run::Speakers;
use sake::win::args::Hwnd;
use sake::win::{Env, Reply, state};
use super::super::needs::{self};
use super::super::Winmm;
use super::super::api::write_word;
use sake_winmm_core::code::Code;
use super::super::{mcicommand, mciwave};
use super::*;

/// 開いているか閉じた動画の装置 `id` への構造体の命令 (mciSendCommandA)。
///
/// # 契約
/// - 前: `id` は開いているか最後に閉じた動画の装置の番号 @caller
/// - 拒む: 測っていない命令・旗と、各々の命令の拒むものは `End`
/// - 後: 開いている装置への命令は各々の答え。閉じた装置の番号への MCI_CLOSE は MCIERR_INVALID_DEVICE_ID で、MCI_STOP は 0x112 (どれも最後のエラーは変えない) @test(sake::guests mcistop::the_default_host_matches_windows) @test(sake::guests mcivideo::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 各々の命令の失敗
#[flux_rs::spec(fn(&mut Ctx<Winmm>, u32, u32, u32, u32) -> Result<Reply, End>)]
pub(crate) fn command(ctx: &mut Ctx<'_, '_, Winmm>, id: u32, command: u32, flags: u32, param: u32) -> Result<Reply, End> {
    if ctx.dll().movies.player.as_ref().is_none_or(|player| player.id != id) {
        return match command {
            MCI_STOP => Ok(Reply::Return(CLOSED_DEVICE)),
            MCI_CLOSE => Ok(Reply::Return(Code::InvalidDeviceId.word())),
            _ => Err(unsupported(API, WinmmCase::UnmeasuredMciDevice)),
        };
    }
    match command {
        MCI_CLOSE if flags == 0 => close(ctx),
        MCI_PLAY => play(ctx, flags, param),
        MCI_STOP => stop(ctx, flags, param),
        MCI_STATUS => status(ctx, flags, param),
        MCI_PAUSE => pause(ctx, flags, param),
        MCI_RESUME => resume(ctx, flags, param),
        MCI_WINDOW => aim(ctx, flags, param),
        MCI_PUT => put(ctx, flags, param),
        _ => Err(unsupported(API, WinmmCase::UnmeasuredMciCommand)),
    }
}

/// 開いている動画の装置。
///
/// # 契約
/// - 拒む: 装置が無ければ内部の不変条件の違反
/// - 後: 開いている装置 @test(sake::guests mcistop::the_default_host_matches_windows)
pub(super) fn player(movies: &mut Movies) -> Result<&mut Player, End> {
    movies.player.as_mut().ok_or(state("動画の装置が無い"))
}

/// MCI_WINDOW: 映すウィンドウを決め、その子に VideoRenderer のウィンドウを作り、渡されたウィンドウを隠す。
///
/// # 契約
/// - 拒む: 測っていない旗か見せ方、二度目の指定、動画と違う大きさのウィンドウは `Unsupported`。スレッドかウィンドウを作れなければ `Limit`
/// - 後: 渡されたウィンドウのクライアントを覆う子が出来て、最後のエラーは 0 で 0 @test(sake::guests mcivideo::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — スレッドを作った後で止まる
#[flux_rs::spec(fn(&mut Ctx<Winmm>, u32, u32) -> Result<Reply, End>)]
pub(super) fn aim(ctx: &mut Ctx<'_, '_, Winmm>, flags: u32, param: u32) -> Result<Reply, End> {
    let [_, target, show, _] = mcicommand::words::<4>(ctx, API, param)?;
    let target = Hwnd(target);
    if flags != WINDOW_FLAGS || show != 0 {
        return Err(unsupported(API, WinmmCase::UnmeasuredMciFlags));
    }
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
/// - 拒む: 測っていない旗、映すウィンドウの無い装置、動画の大きさと違う長方形は `Unsupported`
/// - 後: 映すウィンドウの全体なら、最後のエラーは 0 で 0 @test(sake::guests mcivideo::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Winmm>, u32, u32) -> Result<Reply, End>)]
pub(super) fn put(ctx: &mut Ctx<'_, '_, Winmm>, flags: u32, param: u32) -> Result<Reply, End> {
    let [_, left, top, width, height] = mcicommand::words::<5>(ctx, API, param)?;
    if flags != PUT_FLAGS {
        return Err(unsupported(API, WinmmCase::UnmeasuredMciFlags));
    }
    let player = player(&mut ctx.dll_mut().movies)?;
    let size = player.movie.size();
    if player.stage.is_none() || [left, top, width, height] != [0, 0, u32::from(size.width()), u32::from(size.height())] {
        return Err(unsupported(API, WinmmCase::ScaledMovie));
    }
    succeed(ctx, WinError::SUCCESS)
}

/// MCI_PLAY: 今の所 (MCI_FROM なら頭) から再生を始め、渡されたウィンドウを見せる。
///
/// # 契約
/// - 拒む: 測っていない旗か 0 でない始まり、映すウィンドウの無い装置は `Unsupported`
/// - 後: 待っていた知らせを中断として届け、今から再生が進む。MCI_NOTIFY なら終わりに知らせる。最後のエラーは 0 で 0 @test(sake::guests mcistop::the_default_host_matches_windows) @test(sake::guests mcivideo::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Winmm>, u32, u32) -> Result<Reply, End>)]
pub(super) fn play(ctx: &mut Ctx<'_, '_, Winmm>, flags: u32, param: u32) -> Result<Reply, End> {
    let [callback, from, _] = mcicommand::words::<3>(ctx, API, param)?;
    if flags & !(MCI_NOTIFY | MCI_FROM) != 0 || (flags & MCI_FROM != 0 && from != 0) {
        return Err(unsupported(API, WinmmCase::UnmeasuredMciFlags));
    }
    advance(ctx)?;
    let notice = player(&mut ctx.dll_mut().movies)?.motion.replaying(Replay { from: flags & MCI_FROM != 0, notify: flags & MCI_NOTIFY != 0 });
    match notice {
        Waiting::Aborted => abort(ctx)?,
        Waiting::Superseded => supersede(ctx)?,
        Waiting::Kept => {}
    }
    let now = ctx.now();
    let (winmm, core, env) = ctx.parts();
    let audible = core.speakers == Speakers::Virtual;
    let player = player(&mut winmm.movies)?;
    let stage = player.stage.ok_or(unsupported(API, WinmmCase::MovieWithoutWindow))?;
    if flags & MCI_FROM != 0 {
        player.movie = player.start.clone();
        player.motion = Motion::Stopped { at: Duration::from_nanos(0) };
    }
    player.motion = player.motion.resumed(now);
    if flags & MCI_NOTIFY != 0 {
        player.notify = Some(Hwnd(callback));
    }
    sound_out(player, audible, env);
    wake(ctx)?;
    needs::show_stage(ctx, stage.target)
}

/// 鳴らす先があれば、音の流れを開く。
fn sound_out(player: &mut Player, audible: bool, env: &mut Env<'_>) {
    if let Some(pcm) = player.movie.sound().filter(|_| audible && !player.sounding) {
        player.sounding = true;
        let format = super::super::device::sound(pcm);
        env.outputs.push(Output::Sound(Sound::Open { stream: mciwave::stream(player.id), format }));
    }
}

/// MCI_PAUSE と MCI_RESUME の知らせ。MCI_NOTIFY なら、待っている知らせを置き換えて、終えたことを直ちに届ける。
fn answered_at_once(ctx: &mut Ctx<'_, '_, Winmm>, flags: u32, callback: u32) -> Result<(), End> {
    if flags & MCI_NOTIFY == 0 {
        return Ok(());
    }
    supersede(ctx)?;
    let id = player(&mut ctx.dll_mut().movies)?.id;
    mciwave::tell(ctx, id, Hwnd(callback), Notice::Finished)
}

/// MCI_PAUSE: 今の所で一時停止する。
///
/// # 契約
/// - 拒む: 測っていない旗は `Unsupported`
/// - 後: どの状態からでも一時停止になり、最後のエラーは 0 で 0。MCI_NOTIFY なら直ちに知らせる @test(sake::guests mcipause::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Winmm>, u32, u32) -> Result<Reply, End>)]
pub(super) fn pause(ctx: &mut Ctx<'_, '_, Winmm>, flags: u32, param: u32) -> Result<Reply, End> {
    let [callback] = mcicommand::words::<1>(ctx, API, param)?;
    if flags & !(MCI_NOTIFY | MCI_WAIT) != 0 || flags == MCI_NOTIFY | MCI_WAIT {
        return Err(unsupported(API, WinmmCase::UnmeasuredMciFlags));
    }
    advance(ctx)?;
    let now = ctx.now();
    let (winmm, _, env) = ctx.parts();
    let player = player(&mut winmm.movies)?;
    player.motion = player.motion.paused(now);
    silence(player, env);
    answered_at_once(ctx, flags, callback)?;
    succeed(ctx, WinError::SUCCESS)
}

/// MCI_RESUME: 止まった所から進める。
///
/// # 契約
/// - 拒む: 測っていない旗、映すウィンドウの無い装置は `Unsupported`
/// - 後: 今の所から再生が進み、最後のエラーは 0 で 0。MCI_NOTIFY なら直ちに知らせる @test(sake::guests mcipause::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Winmm>, u32, u32) -> Result<Reply, End>)]
pub(super) fn resume(ctx: &mut Ctx<'_, '_, Winmm>, flags: u32, param: u32) -> Result<Reply, End> {
    let [callback] = mcicommand::words::<1>(ctx, API, param)?;
    if flags & !(MCI_NOTIFY | MCI_WAIT) != 0 || flags == MCI_NOTIFY | MCI_WAIT {
        return Err(unsupported(API, WinmmCase::UnmeasuredMciFlags));
    }
    advance(ctx)?;
    let now = ctx.now();
    let (winmm, core, env) = ctx.parts();
    let audible = core.speakers == Speakers::Virtual;
    let player = player(&mut winmm.movies)?;
    let stage = player.stage.ok_or(unsupported(API, WinmmCase::MovieWithoutWindow))?;
    player.motion = player.motion.resumed(now);
    sound_out(player, audible, env);
    wake(ctx)?;
    answered_at_once(ctx, flags, callback)?;
    needs::show_stage(ctx, stage.target)
}

/// MCI_STOP: 今の所で止める。
///
/// # 契約
/// - 拒む: 測っていない旗は `Unsupported`
/// - 後: 待っていた知らせを中断として届け、MCI_NOTIFY ならその後で終わりを知らせる。最後のエラーは、進んでいたなら ERROR_SXS_KEY_NOT_FOUND、止まっていたなら 0 で、0 @test(sake::guests mcistop::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Winmm>, u32, u32) -> Result<Reply, End>)]
pub(super) fn stop(ctx: &mut Ctx<'_, '_, Winmm>, flags: u32, param: u32) -> Result<Reply, End> {
    let [callback] = mcicommand::words::<1>(ctx, API, param)?;
    if flags != MCI_NOTIFY && flags != MCI_WAIT {
        return Err(unsupported(API, WinmmCase::UnmeasuredMciFlags));
    }
    advance(ctx)?;
    let now = ctx.now();
    let (winmm, _, env) = ctx.parts();
    let player = player(&mut winmm.movies)?;
    let id = player.id;
    let moving = matches!(player.motion, Motion::Playing { .. });
    player.motion = Motion::Stopped { at: player.motion.position(now) };
    silence(player, env);
    abort(ctx)?;
    if flags == MCI_NOTIFY {
        mciwave::tell(ctx, id, Hwnd(callback), Notice::Finished)?;
    }
    succeed(ctx, if moving { WinError::SXS_KEY_NOT_FOUND } else { WinError::SUCCESS })
}

/// MCI_STATUS: 再生の状態・位置・長さ。
///
/// # 契約
/// - 拒む: 測っていない旗か項目は `Unsupported`
/// - 後: MCI_STATUS_MODE は停止・再生・一時停止の値、MCI_STATUS_POSITION は今のコマ、MCI_STATUS_LENGTH はコマの数を書いて、最後のエラーは 0 で 0 @test(sake::guests mcistop::the_default_host_matches_windows) @test(sake::guests mcipause::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Winmm>, u32, u32) -> Result<Reply, End>)]
pub(super) fn status(ctx: &mut Ctx<'_, '_, Winmm>, flags: u32, param: u32) -> Result<Reply, End> {
    let [_, _, item, _] = mcicommand::words::<4>(ctx, API, param)?;
    if flags != STATUS_ITEM || !matches!(item, STATUS_LENGTH | STATUS_POSITION | STATUS_MODE) {
        return Err(unsupported(API, WinmmCase::UnmeasuredMciFlags));
    }
    advance(ctx)?;
    let now = ctx.now();
    let player = player(&mut ctx.dll_mut().movies)?;
    let value = match item {
        STATUS_LENGTH => player.movie.frames(),
        STATUS_POSITION => player.movie.frame_at(player.motion.position(now)),
        _ => player.motion.mode(),
    };
    let (_, core, env) = ctx.parts();
    if !write_word(core.process, env, param.wrapping_add(4), value)? {
        return Err(unsupported(API, WinmmCase::UnwritableMciStruct));
    }
    succeed(ctx, WinError::SUCCESS)
}

/// MCI_CLOSE: 装置を閉じる。
///
/// # 契約
/// - 拒む: 映すウィンドウを壊せなければ `End`
/// - 後: 待っていた知らせを中断として届け、映すウィンドウを壊し、装置が無くなる。最後のエラーは 0 で 0 @test(sake::guests mcistop::the_default_host_matches_windows) @test(sake::guests mcivideo::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 装置を外した後で止まる
pub(super) fn close(ctx: &mut Ctx<'_, '_, Winmm>) -> Result<Reply, End> {
    advance(ctx)?;
    abort(ctx)?;
    let (winmm, _, env) = ctx.parts();
    let mut player = winmm.movies.player.take().ok_or(state("動画の装置が無い"))?;
    winmm.movies.closed = Some(player.id);
    silence(&mut player, env);
    match player.stage {
        Some(stage) => needs::close_screen(ctx, stage.target, stage.screen),
        None => succeed(ctx, WinError::SUCCESS),
    }
}
