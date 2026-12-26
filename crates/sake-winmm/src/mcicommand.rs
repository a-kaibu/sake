//! winmm の MCI の構造体の命令 (`mciSendCommandA`・`mciSendCommandW`)。装置は WAVE ([`super::mciwave`]) と動画 ([`super::mcimovie`])。

use sake_num::{Absent, OrAbsent};
use sake::end::End;
use sake::guest::Va;
use sake::win::api::{Api, api, unsupported};
use sake::win::args::{DeviceNumber, Flags, MessageNumber};
use crate::cases::WinmmCase;
use sake::win::ctx::Ctx;
use sake::win::kernel32::folders::Chars;
use sake::win::args::Hwnd;
use sake::win::Reply;

use super::Winmm;
use super::api::read_words;
use super::mci::{ALL_DEVICES, WAVEAUDIO, fail, play, settle, taken, wave_kind, write_number};
use sake_winmm_core::code::Code;
use sake_winmm_core::unit::Unit;
use super::mciwave::{self, After, Request};
use sake_winmm_core::words::{Goal, Reach, Track};
use super::{mcimovie, needs};

/// 実装している MCI の構造体の関数。
pub static APIS: [Api; 2] = [
    api!(Winmm, "mciSendCommandA", mci_send_command_a, loads Unmeasured),
    api!(Winmm, "mciSendCommandW", mci_send_command_w, loads Unmeasured),
];

/// MCI_OPEN。
const MCI_OPEN: u32 = 0x0803;
/// MCI_CLOSE。
const MCI_CLOSE: u32 = 0x0804;
/// MCI_PLAY。
const MCI_PLAY: u32 = 0x0806;
/// MCI_SEEK。
const MCI_SEEK: u32 = 0x0807;
/// MCI_STOP。
const MCI_STOP: u32 = 0x0808;
/// MCI_PAUSE。
const MCI_PAUSE: u32 = 0x0809;
/// MCI_GETDEVCAPS。
const MCI_GETDEVCAPS: u32 = 0x080B;
/// MCI_SET。
const MCI_SET: u32 = 0x080D;
/// MCI_STATUS。
const MCI_STATUS: u32 = 0x0814;
/// MCI_RESUME。
const MCI_RESUME: u32 = 0x0855;
/// MCI の命令の番号の初めと終わり (MCI_FIRST から、MCI_USER_MESSAGES の前まで)。
const MCI_MESSAGES: std::ops::Range<u32> = 0x0800..0x0C00;
/// 知らない命令と測った番号。
const NOT_A_MESSAGE: u32 = 0x09FF;

/// MCI_NOTIFY。
const NOTIFY: u32 = 0x0001;
/// MCI_WAIT。
const WAIT: u32 = 0x0002;
/// MCI_FROM。
const FROM: u32 = 0x0004;
/// MCI_TO。
const TO: u32 = 0x0008;
/// MCI_TRACK。
const TRACK: u32 = 0x0010;
/// MCI_SEEK_TO_START。
const SEEK_START: u32 = 0x0100;
/// MCI_SEEK_TO_END。
const SEEK_END: u32 = 0x0200;
/// MCI_STATUS_ITEM・MCI_GETDEVCAPS_ITEM。
const ITEM: u32 = 0x0100;
/// MCI_STATUS_START。
const STATUS_START: u32 = 0x0200;
/// MCI_SET_TIME_FORMAT。
const SET_FORMAT: u32 = 0x0400;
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
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 命令の途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Winmm>, &str, Chars, (DeviceNumber, MessageNumber, Flags, Va)) -> Result<Reply, End>)]
fn send_command(ctx: &mut Ctx<'_, '_, Winmm>, api: &'static str, chars: Chars, (id, command, flags, param): (DeviceNumber, MessageNumber, Flags, Va)) -> Result<Reply, End> {
    if command.0 == MCI_OPEN {
        return open_command(ctx, api, chars, (id.0, flags.0, param.get()));
    }
    if id.0 == ALL_DEVICES {
        return Err(unsupported(api, WinmmCase::UnmeasuredMciDevice));
    }
    match ctx.dll().decks.owner(id.0) {
        Some(owner) if owner == ctx.thread() => return wave_command(ctx, api, id.0, (command.0, flags.0, param.get())),
        Some(_) => return Err(unsupported(api, WinmmCase::MciOfOtherThread)),
        None => {}
    }
    if ctx.dll().movies.knows(id.0) {
        return match chars {
            Chars::Ansi => mcimovie::command(ctx, id.0, command.0, flags.0, param.get()),
            Chars::Wide => Err(unsupported(api, WinmmCase::WideMovieCommand)),
        };
    }
    Ok(Reply::Return(Code::InvalidDeviceId.word()))
}

/// MCI_OPEN_PARMS の語。
///
/// # 契約
/// - 拒む: 読めなければ `Unsupported`
/// - 後: 構造体の `N` 個の語 @test(sake::guests mciwave::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 読む途中の kome の失敗
///
/// 篩型で絞らない: 番地や語はどの値でも (ゲストのメモリを読み書きするだけ)
#[flux_rs::spec(fn(&mut Ctx<Winmm>, &str, u32) -> Result<[u32; _], End>)]
pub(super) fn words<const N: usize>(ctx: &mut Ctx<'_, '_, Winmm>, api: &'static str, param: u32) -> Result<[u32; N], End> {
    let (_, core, env) = ctx.parts();
    read_words::<N>(core.process, env, param)?.ok_or(unsupported(api, WinmmCase::UnreadableMciStruct))
}

/// MCI_OPEN。
///
/// # 契約
/// - 拒む: 測っていない旗か装置の種類、読めない構造体や名前は `End`
/// - 後: 種類の名前か番号か拡張子が WAVE ならファイルを読んで開き ([`mciwave::open`])、動画なら [`mcimovie::open`]。知らない種類は MCIERR_INVALID_DEVICE_NAME、使っている別名は MCIERR_DUPLICATE_ALIAS @test(sake::guests mcistop::the_default_host_matches_windows) @test(sake::guests mciwave::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 名前を読むかファイルを開く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Winmm>, &str, Chars, (u32, u32, u32)) -> Result<Reply, End>)]
fn open_command(ctx: &mut Ctx<'_, '_, Winmm>, api: &'static str, chars: Chars, (id, flags, param): (u32, u32, u32)) -> Result<Reply, End> {
    let plain = flags & !WAIT;
    if id != 0 || plain & OPEN_ELEMENT == 0 || plain & !(OPEN_ELEMENT | OPEN_ALIAS | OPEN_TYPE | OPEN_TYPE_ID) != 0 {
        return Err(unsupported(api, WinmmCase::UnmeasuredMciFlags));
    }
    let [_, _, kind, element, alias] = words::<5>(ctx, api, param)?;
    let at = Va::new(param.wrapping_add(4));
    let kind = match (plain & OPEN_TYPE != 0, plain & OPEN_TYPE_ID != 0) {
        (true, true) if kind == sake_winmm_core::wave::status::DEVTYPE_WAVEFORM_AUDIO => Some(WAVEAUDIO.to_owned()),
        (true, false) => match needs::command_text(ctx, api, kind, chars)? {
            Ok(text) => Some(text),
            Err(reply) => return Ok(reply),
        },
        (false, false) => None,
        (true | false, true) => return Err(unsupported(api, WinmmCase::UnmeasuredMciFlags)),
    };
    if kind.as_deref().is_some_and(|kind| kind.eq_ignore_ascii_case(mcimovie::MPEGVIDEO)) {
        return if chars == Chars::Ansi && flags == OPEN_ELEMENT | OPEN_TYPE { mcimovie::open(ctx, element, at) } else { Err(unsupported(api, WinmmCase::WideMovieCommand)) };
    }
    let file = match needs::command_text(ctx, api, element, chars)? {
        Ok(text) => text,
        Err(reply) => return Ok(reply),
    };
    if let Err(code) = wave_kind(api, kind.as_deref(), &file)? {
        ctx.dll_mut().mci.used = true;
        return fail(ctx, code);
    }
    let alias = if plain & OPEN_ALIAS == 0 {
        None
    } else {
        match needs::command_text(ctx, api, alias, chars)? {
            Ok(text) => Some(text),
            Err(reply) => return Ok(reply),
        }
    };
    if let Some(code) = taken(ctx.dll(), alias.as_deref().absent(Absent::Omitted, &file), alias.is_some()) {
        return Ok(Reply::Return(code.word()));
    }
    let (path, full) = needs::wave_file(ctx, api, &file)?;
    mciwave::open(ctx, &path, Request { api: sake::win::leaf::called(crate::TABLES, api)?, name: alias.absent(Absent::Omitted, file), full, after: After::Number { at } })
}

/// 開いている WAVE の装置 `id` への構造体の命令。
///
/// # 契約
/// - 拒む: 測っていない命令か旗、読み書きできない構造体は `Unsupported`、各々の命令の拒むものは `End`
/// - 後: 命令をして、最後のエラーは 0。要る旗が無ければ MCIERR_MISSING_PARAMETER、知らない命令は MCIERR_UNRECOGNIZED_COMMAND @test(sake::guests mciwave::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 命令の途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Winmm>, &str, u32, (u32, u32, u32)) -> Result<Reply, End>)]
fn wave_command(ctx: &mut Ctx<'_, '_, Winmm>, api: &'static str, id: u32, (command, flags, param): (u32, u32, u32)) -> Result<Reply, End> {
    let known = match command {
        MCI_PLAY => NOTIFY | WAIT | FROM | TO,
        MCI_STOP => NOTIFY | WAIT,
        MCI_CLOSE | MCI_PAUSE | MCI_RESUME => WAIT,
        MCI_SEEK => WAIT | TO | SEEK_START | SEEK_END,
        MCI_GETDEVCAPS => WAIT | ITEM,
        MCI_SET => WAIT | SET_FORMAT,
        MCI_STATUS => WAIT | ITEM | STATUS_START | TRACK,
        NOT_A_MESSAGE => return fail(ctx, Code::UnrecognizedCommand),
        other if !MCI_MESSAGES.contains(&other) => return fail(ctx, Code::UnrecognizedCommand),
        _ => return Err(unsupported(api, WinmmCase::UnmeasuredMciCommand)),
    };
    if flags & !known != 0 {
        return Err(unsupported(api, WinmmCase::UnmeasuredMciFlags));
    }
    let notify = if flags & NOTIFY == 0 {
        None
    } else {
        let [callback] = words::<1>(ctx, api, param)?;
        Some(Hwnd(callback))
    };
    let result = match command {
        MCI_PLAY => {
            let mut reach = Reach::default();
            if flags & (FROM | TO) != 0 {
                let [_, from, to] = words::<3>(ctx, api, param)?;
                reach = Reach { from: (flags & FROM != 0).then_some(from), to: (flags & TO != 0).then_some(to) };
            }
            let started = play(ctx, api, id, reach, notify, flags & WAIT != 0)?;
            if started.is_ok() && flags & WAIT != 0 {
                return mciwave::wait_for_end(ctx, id);
            }
            started
        }
        MCI_STOP => Ok(mciwave::stop(ctx, id, notify)?),
        MCI_PAUSE => mciwave::pause(ctx, id)?,
        MCI_RESUME => mciwave::resume(ctx, id)?,
        MCI_SEEK => match seek_goal(ctx, api, flags, param)? {
            Ok(goal) => mciwave::seek(ctx, id, goal)?,
            Err(code) => Err(code),
        },
        MCI_SET => set(ctx, api, id, flags, param)?,
        MCI_GETDEVCAPS | MCI_STATUS => query(ctx, api, id, (command, flags, param))?,
        _ => Ok(mciwave::drop_deck(ctx, id)?),
    };
    settle(ctx, result)
}

/// MCI_SEEK の行き先。
///
/// # 契約
/// - 拒む: 行き先の旗が二つ以上 (測っていない) か、読めない構造体は `Unsupported`
/// - 後: 旗の指す行き先。旗が無ければ MCIERR_MISSING_PARAMETER @test(sake::guests mciwave::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 読む途中の kome の失敗
///
/// 篩型で絞らない: 番地や語はどの値でも (ゲストのメモリを読み書きするだけ)
#[flux_rs::spec(fn(&mut Ctx<Winmm>, &str, u32, u32) -> Result<Result<Goal, Code>, End>)]
fn seek_goal(ctx: &mut Ctx<'_, '_, Winmm>, api: &'static str, flags: u32, param: u32) -> Result<Result<Goal, Code>, End> {
    Ok(match flags & !WAIT {
        0 => Err(Code::MissingParameter),
        SEEK_START => Ok(Goal::Start),
        SEEK_END => Ok(Goal::End),
        TO => {
            let [_, to] = words::<2>(ctx, api, param)?;
            Ok(Goal::At(to))
        }
        _ => return Err(unsupported(api, WinmmCase::UnmeasuredMciFlags)),
    })
}

/// MCI_SET の時の単位。
///
/// # 契約
/// - 拒む: 読めない構造体は `Unsupported`
/// - 後: 装置の単位を変える。旗が無ければ MCIERR_MISSING_PARAMETER、無い単位は MCIERR_BAD_TIME_FORMAT @test(sake::guests mciwave::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 読む途中の kome の失敗
///
/// 篩型で絞らない: 番地や語はどの値でも (ゲストのメモリを読み書きするだけ)
#[flux_rs::spec(fn(&mut Ctx<Winmm>, &str, u32, u32, u32) -> Result<Result<(), Code>, End>)]
fn set(ctx: &mut Ctx<'_, '_, Winmm>, api: &'static str, id: u32, flags: u32, param: u32) -> Result<Result<(), Code>, End> {
    if flags & SET_FORMAT == 0 {
        return Ok(Err(Code::MissingParameter));
    }
    let [_, format] = words::<2>(ctx, api, param)?;
    let Some(unit) = Unit::of(format) else { return Ok(Err(Code::BadTimeFormat)) };
    mciwave::set_unit(ctx, id, unit)?;
    Ok(Ok(()))
}

/// MCI_STATUS と MCI_GETDEVCAPS: 項目の値を構造体に書く。
///
/// # 契約
/// - 拒む: 測っていない項目か、読み書きできない構造体は `Unsupported`
/// - 後: 項目の値を二つ目の語に書く。旗が無ければ MCIERR_MISSING_PARAMETER @test(sake::guests mciwave::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: 番地や語はどの値でも (ゲストのメモリを読み書きするだけ)
#[flux_rs::spec(fn(&mut Ctx<Winmm>, &str, u32, (u32, u32, u32)) -> Result<Result<(), Code>, End>)]
fn query(ctx: &mut Ctx<'_, '_, Winmm>, api: &'static str, id: u32, (command, flags, param): (u32, u32, u32)) -> Result<Result<(), Code>, End> {
    if flags & ITEM == 0 {
        return Ok(Err(Code::MissingParameter));
    }
    let [_, _, item] = words::<3>(ctx, api, param)?;
    let value = if command == MCI_GETDEVCAPS {
        Ok(sake_winmm_core::wave::status::capability(item).ok_or(unsupported(api, WinmmCase::UnmeasuredMciFlags))?)
    } else {
        let track = match (flags & TRACK != 0, flags & STATUS_START != 0) {
            (false, false) => Track::Whole,
            (false, true) => Track::Start,
            (true, false) => {
                let [_, _, _, number] = words::<4>(ctx, api, param)?;
                Track::Number(number)
            }
            (true, true) => return Err(unsupported(api, WinmmCase::UnmeasuredMciFlags)),
        };
        mciwave::status(ctx, api, id, item, track)?
    };
    match value {
        Ok(value) => write_number(ctx, api, Va::new(param.wrapping_add(4)), value).map(Ok),
        Err(code) => Ok(Err(code)),
    }
}

/// `mciSendCommandA`。
///
/// # 契約
/// - 拒む: [`send_command`] の拒むもの
/// - 後: [`send_command`] のバイトの形 @test(sake::guests mciwave::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — [`send_command`] の失敗
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Winmm>, (DeviceNumber, MessageNumber, Flags, Va)) -> Result<Reply, End>)]
fn mci_send_command_a(ctx: &mut Ctx<'_, '_, Winmm>, args: (DeviceNumber, MessageNumber, Flags, Va)) -> Result<Reply, End> {
    send_command(ctx, "mciSendCommandA", Chars::Ansi, args)
}

/// `mciSendCommandW`。
///
/// # 契約
/// - 拒む: [`send_command`] の拒むもの
/// - 後: [`send_command`] の UTF-16 の形 @test(sake::guests mciwave::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — [`send_command`] の失敗
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Winmm>, (DeviceNumber, MessageNumber, Flags, Va)) -> Result<Reply, End>)]
fn mci_send_command_w(ctx: &mut Ctx<'_, '_, Winmm>, args: (DeviceNumber, MessageNumber, Flags, Va)) -> Result<Reply, End> {
    send_command(ctx, "mciSendCommandW", Chars::Wide, args)
}
