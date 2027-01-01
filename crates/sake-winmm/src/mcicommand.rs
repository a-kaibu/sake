//! winmm の MCI の構造体の命令 (`mciSendCommandA`・`mciSendCommandW`)。装置は WAVE ([`super::mciwave`]) と動画 ([`super::mcimovie`])。

mod opening;
use self::opening::{open_command};
use sake::end::End;
use sake::win::api::{Api, api, unsupported};
use sake::win::args::{DeviceNumber, Flags, MessageNumber};
use crate::cases::WinmmCase;
use sake::win::ctx::Ctx;
use sake_kernel32::folders::Chars;
use sake::win::Reply;

use super::Winmm;
use super::mci::{ALL_DEVICES, MciCase, fail, play, settle};
use super::mciparams;
use sake_winapi::portable::{MciParamsAt, SizeT};
use sake::win::step::{Guest, ended};
use sake_winmm_core::command::{self, Asked, Message, WaveCommand};
use sake_winmm_core::mciparams::{CAPABILITY, STATUS};
use sake_winmm_core::code::Code;
use super::mciwave::{self};
use super::mcimovie;

/// 実装している MCI の構造体の関数。
pub static APIS: [Api; 2] = [
    api!(Winmm, "mciSendCommandA", portable mci_send_command_a, loads Unmeasured),
    api!(Winmm, "mciSendCommandW", portable mci_send_command_w, loads Unmeasured),
];

/// MCI_OPEN。
const MCI_OPEN: u32 = 0x0803;
/// MCI_OPEN_ELEMENT。
const OPEN_ELEMENT: u32 = 0x0200;
/// MCI_OPEN_ALIAS。
const OPEN_ALIAS: u32 = 0x0400;
/// MCI_OPEN_TYPE_ID。
const OPEN_TYPE_ID: u32 = 0x1000;
/// MCI_OPEN_TYPE。
const OPEN_TYPE: u32 = 0x2000;

/// mciSendCommandA・W の処理。
///
/// # 契約
/// - 拒む: 測っていない命令・旗・装置の番号、別のスレッドが開いた WAVE の装置、W 版の動画の命令、各々の命令の拒むものは `End`
/// - 後: MCI_OPEN は [`open_command`]。開いている WAVE の装置は [`wave_command`]、動画の装置と閉じた動画の番号は [`mcimovie::command`]。開いていない番号は MCIERR_INVALID_DEVICE_ID で、最後のエラーを変えない @test(sake::guests mcistop::the_default_host_matches_windows) @test(sake::guests mciwave::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Winmm>, &str, Chars, (DeviceNumber, MessageNumber, SizeT, MciParamsAt)) -> Result<Reply, End>)]
fn send_command(ctx: &mut Ctx<'_, '_, Winmm>, api: &'static str, chars: Chars, (id, command, flags, param): (DeviceNumber, MessageNumber, SizeT, MciParamsAt)) -> Result<Reply, End> {
    // fdwCommand は番地の幅。定義された旗はどれも下の 32 ビットにある。
    let flags = Flags(u32::try_from(flags.0).map_err(|_| unsupported(api, MciCase::UnmeasuredMciFlags))?);
    if command.0 == MCI_OPEN {
        return open_command(ctx, api, chars, (id.0, flags.0, param));
    }
    if id.0 == ALL_DEVICES {
        return Err(unsupported(api, WinmmCase::UnmeasuredMciDevice));
    }
    match ctx.dll().decks.owner(id.0) {
        Some(owner) if owner == ctx.thread() => return wave_command(ctx, api, id.0, (command.0, flags.0, param)),
        Some(_) => return Err(unsupported(api, MciCase::MciOfOtherThread)),
        None => {}
    }
    if ctx.dll().movies.knows(id.0) {
        return match chars {
            Chars::Ansi => mcimovie::command(ctx, id.0, Message { number: command.0, flags: flags.0 }, param),
            Chars::Wide => Err(unsupported(api, WinmmCase::WideMovieCommand)),
        };
    }
    Ok(Reply::Return(Code::InvalidDeviceId.word()))
}

/// 開いている WAVE の装置 `id` への構造体の命令。
///
/// # 契約
/// - 拒む: [`command::wave_command`] の拒むもの、各々の命令の拒むものは `End`
/// - 後: 命令をして、最後のエラーは 0。読めない命令の組は [`command::wave_command`] の誤りの番号 @test(sake::guests mciwave::the_default_host_matches_windows)
fn wave_command(ctx: &mut Ctx<'_, '_, Winmm>, api: &'static str, id: u32, (message, flags, param): (u32, u32, MciParamsAt)) -> Result<Reply, End> {
    let process = ctx.process();
    let mut guest = Guest::new(ctx.env(), process);
    let asked = command::wave_command(&mut guest, mciparams::places(param), Message { number: message, flags }).map_err(|halt| ended(api, halt))?;
    let Asked { command, wait, notify } = match asked {
        Ok(asked) => asked,
        Err(code) => return fail(ctx, code),
    };
    let result = match command {
        WaveCommand::Play(reach) => {
            let started = play(ctx, api, id, reach, notify, wait)?;
            if started.is_ok() && wait {
                return mciwave::wait_for_end(ctx, id);
            }
            started
        }
        WaveCommand::Stop => Ok(mciwave::stop(ctx, id, notify)?),
        WaveCommand::Pause => mciwave::pause(ctx, id)?,
        WaveCommand::Resume => mciwave::resume(ctx, id)?,
        WaveCommand::Seek(goal) => mciwave::seek(ctx, id, goal)?,
        WaveCommand::SetUnit(unit) => Ok(mciwave::set_unit(ctx, id, unit)?),
        WaveCommand::Status(item, track) => match mciwave::status(ctx, api, id, item, track)? {
            Ok(value) => Ok(mciparams::write(ctx, api, param, (&STATUS, 1), value)?),
            Err(code) => Err(code),
        },
        WaveCommand::Capability(value) => Ok(mciparams::write(ctx, api, param, (&CAPABILITY, 1), value)?),
        WaveCommand::Close => Ok(mciwave::drop_deck(ctx, id)?),
    };
    settle(ctx, result)
}

/// `mciSendCommandA`。
///
/// # 契約
/// - 拒む: [`send_command`] の拒むもの
/// - 後: [`send_command`] のバイトの形 @test(sake::guests mciwave::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — [`send_command`] の失敗
#[flux_rs::spec(fn(&mut Ctx<Winmm>, (DeviceNumber, MessageNumber, SizeT, MciParamsAt)) -> Result<Reply, End>)]
fn mci_send_command_a(ctx: &mut Ctx<'_, '_, Winmm>, args: (DeviceNumber, MessageNumber, SizeT, MciParamsAt)) -> Result<Reply, End> {
    send_command(ctx, "mciSendCommandA", Chars::Ansi, args)
}

/// `mciSendCommandW`。
///
/// # 契約
/// - 拒む: [`send_command`] の拒むもの
/// - 後: [`send_command`] の UTF-16 の形 @test(sake::guests mciwave::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — [`send_command`] の失敗
#[flux_rs::spec(fn(&mut Ctx<Winmm>, (DeviceNumber, MessageNumber, SizeT, MciParamsAt)) -> Result<Reply, End>)]
fn mci_send_command_w(ctx: &mut Ctx<'_, '_, Winmm>, args: (DeviceNumber, MessageNumber, SizeT, MciParamsAt)) -> Result<Reply, End> {
    send_command(ctx, "mciSendCommandW", Chars::Wide, args)
}
