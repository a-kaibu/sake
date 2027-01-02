//! 開いた動画の装置への命令を行う。規則は Windows 実機 (guest/mcivideo.golden)。装置の進み方は [`super::device`]。
//! ウィンドウに触れる分は結果 ([`Outcome`]) として呼び手に返す。

use kome::Instant;
use sake_core::end::Broken;
use sake_winapi::args::Hwnd;
use sake_winapi::error::WinError;
use sake_winapi::step::Halt;

use super::device::{Device, Stage, Stuck};
use super::motion::Motion;
use super::query::{Asked, Status, capability, rectangle};
use crate::code::Code;
use crate::command::movie::MovieCommand;
use crate::command::refused;
use crate::effect::Effects;
use crate::mci::{MciCase, Notice};
use crate::table::Movies;

#[cfg(test)]
mod tests;

/// 命令を行う時の様子。
#[derive(Clone, Copy, Debug)]
pub struct World {
    /// 今の時刻。
    pub now: Instant,
    /// 仮想の音の装置があるか。
    pub audible: bool,
}

/// 命令の結果。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Outcome {
    /// 成功を答えて、最後のエラーを値にする。
    Succeeded(WinError),
    /// 失敗。
    Failed(Code),
    /// MCI_STATUS の値を構造体に書いて成功を答える。
    Status(u32),
    /// MCI_GETDEVCAPS の値を構造体に書いて成功を答える。
    Capability(u32),
    /// 映像の長方形 (左・上・幅・高さ) を構造体に書いて成功を答える。
    Rectangle([u32; 4]),
    /// 映すウィンドウを見せる。
    Show(Hwnd),
    /// 装置を閉じた。映していたウィンドウがあれば戻す。
    Close(Option<Stage>),
    /// 映すウィンドウを決める。
    Aim(Hwnd),
}

/// 開いている装置。
fn player(movies: &mut Movies) -> Result<&mut Device, Halt> {
    movies.player.as_mut().ok_or(Halt::Broken(Broken::State("動画の装置が無い")))
}

/// 開いている動画を今の時刻まで進め、次に進める時刻を返す。
///
/// # 契約
/// - 拒む: 復号できない動画。時計の終わりは内部の不変条件の違反
/// - 後: 装置が無ければ `None` で何もしない @test(prop_movie_commands_act_on_the_device)
///
/// # Errors
///
/// 復号できないか、次の時刻が無い。
pub fn advance(movies: &mut Movies, now: Instant, effects: &mut Effects) -> Result<Option<Instant>, Halt> {
    let Some(device) = movies.player.as_mut() else { return Ok(None) };
    device.advance(now, effects).map_err(|stuck| match stuck {
        Stuck::Broken => refused(MciCase::BrokenMovie),
        Stuck::ClockEnd => Halt::Broken(Broken::State("動画の次の時刻")),
    })
}

/// MCI_PAUSE と MCI_RESUME と MCI_SET の MCI_NOTIFY は直ちに届く。
fn answered_at_once(movies: &mut Movies, notify: Option<Hwnd>, effects: &mut Effects) -> Result<(), Halt> {
    if let Some(window) = notify {
        player(movies)?.answer_at_once(window, effects);
    }
    Ok(())
}

/// 今の所から再生を進めて、映すウィンドウを返す。
fn proceed(movies: &mut Movies, World { now, audible }: World, effects: &mut Effects) -> Result<Stage, Halt> {
    player(movies)?.proceed(now, audible, effects).ok_or(refused(MciCase::MovieWithoutWindow))
}

/// 映すウィンドウ `client` の大きさが動画と同じで、まだ決めていないことを確かめる。
///
/// # 契約
/// - 拒む: 二度目の指定、動画と違う大きさ (ウィンドウが無い `None` も) @test(prop_movie_commands_act_on_the_device)
///
/// # Errors
///
/// 扱わない使い方。
pub fn aimable(movies: &mut Movies, client: Option<sake_geom::Size<u32>>) -> Result<(), Halt> {
    let player = player(movies)?;
    if player.stage.is_some() {
        return Err(refused(MciCase::SecondMovieWindow));
    }
    let size = player.movie.size();
    if client != Some(sake_geom::Size { width: u32::from(size.width()), height: u32::from(size.height()) }) {
        return Err(refused(MciCase::ScaledMovie));
    }
    Ok(())
}

/// 開いている動画の装置へ命令 `command` を行う。
///
/// # 契約
/// - 拒む: 映すウィンドウの無い再生、動画と違う大きさや場所への配置、再生中の時の単位の変更、測っていない項目
/// - 後: 命令の結果。閉じた装置は番号を覚えて無くなる @test(prop_movie_commands_act_on_the_device) @test(sake::guests mcivideo::the_default_host_matches_windows)
///
/// # Errors
///
/// 扱わない使い方と、装置が無いという内部の不変条件の違反。
pub fn run(movies: &mut Movies, command: MovieCommand, world: World, effects: &mut Effects) -> Result<Outcome, Halt> {
    let succeeded = Outcome::Succeeded(WinError::SUCCESS);
    let moment = world.now;
    match command {
        MovieCommand::Close => {
            advance(movies, moment, effects)?;
            let device = player(movies)?;
            device.release_notice(Notice::Aborted, effects);
            device.silence(effects);
            let device = movies.player.take().ok_or(Halt::Broken(Broken::State("動画の装置が無い")))?;
            movies.closed = Some(device.id);
            Ok(Outcome::Close(device.stage))
        }
        MovieCommand::Play { asked, callback } => {
            advance(movies, moment, effects)?;
            player(movies)?.replay(asked, callback, effects);
            Ok(Outcome::Show(proceed(movies, world, effects)?.target))
        }
        MovieCommand::Stop { notify } => {
            advance(movies, moment, effects)?;
            let moving = player(movies)?.stop(notify, moment, effects);
            Ok(Outcome::Succeeded(if moving { WinError::SXS_KEY_NOT_FOUND } else { WinError::SUCCESS }))
        }
        MovieCommand::Pause { notify } => {
            advance(movies, moment, effects)?;
            player(movies)?.pause(moment, effects);
            answered_at_once(movies, notify, effects)?;
            Ok(succeeded)
        }
        MovieCommand::Resume { notify } => {
            advance(movies, moment, effects)?;
            let stage = proceed(movies, world, effects)?;
            answered_at_once(movies, notify, effects)?;
            Ok(Outcome::Show(stage.target))
        }
        MovieCommand::Status(item) => {
            advance(movies, moment, effects)?;
            let device = player(movies)?;
            let status = Status { movie: &device.movie, motion: device.motion, at: device.motion.position(moment), format: device.format };
            status.item(item).map(Outcome::Status).ok_or(refused(MciCase::UnmeasuredMciFlags))
        }
        MovieCommand::SetFormat { format, notify } => {
            advance(movies, moment, effects)?;
            let device = player(movies)?;
            if matches!(device.motion, Motion::Playing { .. }) {
                return Err(refused(MciCase::UnmeasuredMciFlags));
            }
            if notify.is_some() && device.notify.is_some() {
                return Err(refused(MciCase::UnmeasuredMciNotify));
            }
            device.format = format;
            answered_at_once(movies, notify, effects)?;
            Ok(succeeded)
        }
        MovieCommand::Capability(item) => match capability(item, player(movies)?.movie.sound().is_some()) {
            Asked::Answer(value) => Ok(Outcome::Capability(value)),
            Asked::Unsupported => Ok(Outcome::Failed(Code::UnsupportedFunction)),
            Asked::Unmeasured => Err(refused(MciCase::UnmeasuredMciFlags)),
        },
        MovieCommand::Where => Ok(Outcome::Rectangle(rectangle(player(movies)?.movie.size()))),
        MovieCommand::Window(target) => Ok(Outcome::Aim(target)),
        MovieCommand::Put(area) => {
            let device = player(movies)?;
            let size = device.movie.size();
            if device.stage.is_none() || area != [0, 0, u32::from(size.width()), u32::from(size.height())] {
                return Err(refused(MciCase::ScaledMovie));
            }
            Ok(succeeded)
        }
    }
}
