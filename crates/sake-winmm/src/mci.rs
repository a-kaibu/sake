//! winmm の MCI の、文字列の命令 ([`super::mcistring`]) と構造体の命令 ([`super::mcicommand`]) が分け合うものと、装置の番号
//! (`mciGetDeviceIDA`・`mciGetDeviceIDW`)。
//!
//! 装置は WAVE ([`super::mciwave`]) と動画 ([`super::mcimovie`])。番号は両方で分け合い、最も小さい空いている数を使う。

use sake_save::Save;
use sake::end::End;
use sake::guest::Va;
use sake::win::api::{Api, api, unsupported};
use crate::cases::WinmmCase;
use sake::win::ctx::Ctx;
use sake::win::error::WinError;
use sake::win::args::Hwnd;
use sake::win::{Reply, state};

use super::Winmm;
use super::api::write_word;
use sake_winmm_core::code::Code;
use sake_winmm_core::words::Reach;
pub(super) use sake_winmm_core::mci::{ALL, ALL_DEVICES, MciCase, WAVEAUDIO, is_wave_name, known_type};
use sake_winmm_core::mci::{Naming, mci_get_device_id_a, mci_get_device_id_w};
use super::mciwave;

/// 装置の番号の関数。
pub static APIS: [Api; 2] = [
    api!(Winmm, "mciGetDeviceIDA", pure(naming) mci_get_device_id_a, loads Unmeasured),
    api!(Winmm, "mciGetDeviceIDW", pure(naming) mci_get_device_id_w, loads Unmeasured),
];

pub(super) use sake_winmm_core::wave::status::{STATUS_FORMAT, STATUS_MEDIA, STATUS_MODE, STATUS_READY};

/// 装置を探す関数の借りる状態。
fn naming<'a>(ctx: &'a mut Ctx<'_, '_, Winmm>) -> Naming<'a> {
    let process = ctx.process();
    let thread = ctx.thread();
    let (winmm, core, env) = ctx.parts();
    Naming { guest: sake::win::step::Guest::new(env, process), devices: &winmm.decks, thread, code_page: core.code_page }
}

/// プロセスの MCI の状態。
#[derive(Debug, Default, Save)]
pub struct Mci {
    /// 動画の装置を一度でも開こうとした (初めて開けたときだけ最後のエラーが違う)。
    pub(super) used: bool,
    /// 開いていない別名への文字列の命令があった (初めてのものだけが最後のエラーを 0 にする)。
    pub(super) missed: bool,
}

/// 最後のエラーを 0 にして 0 (MCI の成功) を返す。
///
/// # 契約
/// - 拒む: 最後のエラーを書けなければ `End`
/// - 後: 最後のエラーが 0 で、答えが 0 @test(sake::guests mciwave::the_default_host_matches_windows)
pub(super) fn succeed(ctx: &mut Ctx<'_, '_, Winmm>) -> Result<Reply, End> {
    settle(ctx, Ok(()))
}

/// 装置の失敗: 最後のエラーを 0 にして `code` を返す。
///
/// # 契約
/// - 拒む: 最後のエラーを書けなければ `End`
/// - 後: 最後のエラーが 0 で、答えが `code` の番号 @test(sake::guests mciwave::the_default_host_matches_windows)
pub(super) fn fail(ctx: &mut Ctx<'_, '_, Winmm>, code: Code) -> Result<Reply, End> {
    settle(ctx, Err(code))
}

/// 装置の命令の結果を、最後のエラーを 0 にして返す。
///
/// # 契約
/// - 拒む: 最後のエラーを書けなければ `End`
/// - 後: 最後のエラーが 0 で、答えが 0 か誤りの番号 @test(sake::guests mciwave::the_default_host_matches_windows)
pub(super) fn settle(ctx: &mut Ctx<'_, '_, Winmm>, result: Result<(), Code>) -> Result<Reply, End> {
    ctx.set_last_error(WinError::SUCCESS)?;
    let word = match result {
        Ok(()) => 0,
        Err(code) => code.word(),
    };
    Ok(Reply::Return(word))
}

/// 新しい装置の番号。
///
/// # 契約
/// - 後: WAVE の装置にも動画の装置にも使っていない、1 から数えて最も小さい数 @test(sake::guests mciwave::the_default_host_matches_windows)
pub(super) fn lowest_free(winmm: &Winmm) -> Result<u32, End> {
    (1..u32::MAX).find(|id| !winmm.decks.open(*id) && !winmm.movies.open(*id)).ok_or(state("MCI の装置の番号が尽きた"))
}

/// 構造体の語 `at` に `value` を書く。
///
/// # 契約
/// - 拒む: 書けなければ `Unsupported`
/// - 後: `at` に `value` がある @test(sake::guests mciwave::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Winmm>, &str, Va, u32) -> Result<(), End>)]
pub(super) fn write_number(ctx: &mut Ctx<'_, '_, Winmm>, api: &'static str, at: Va, value: u32) -> Result<(), End> {
    let (_, core, env) = ctx.parts();
    if write_word(core.process, env, at.get(), value)? { Ok(()) } else { Err(unsupported(api, WinmmCase::UnwritableMciStruct)) }
}

/// 名前 `name` を今使えない訳。
///
/// # 契約
/// - 拒む: 使っていない名前なら `None`
/// - 後: 使っている名前なら、別名 (`alias`) は MCIERR_DUPLICATE_ALIAS、ファイルの名前は MCIERR_DEVICE_OPEN @test(sake::guests mciwave::the_default_host_matches_windows)
pub(super) fn taken(winmm: &Winmm, name: &str, alias: bool) -> Option<Code> {
    winmm.decks.named(name).map(|_| if alias { Code::DuplicateAlias } else { Code::DeviceOpen })
}

/// 種類の名前 `kind` (無ければファイルの拡張子) が WAVE の装置か。
///
/// # 契約
/// - 拒む: 他の装置の種類か、種類の無い他の拡張子 (測っていない) は `Unsupported`
/// - 後: WAVE なら成功、知らない種類なら MCIERR_INVALID_DEVICE_NAME @test(sake::guests mciwave::the_default_host_matches_windows)
pub(super) fn wave_kind(api: &'static str, kind: Option<&str>, file: &str) -> Result<Result<(), Code>, End> {
    match kind {
        Some(kind) if kind.eq_ignore_ascii_case(WAVEAUDIO) => Ok(Ok(())),
        Some(kind) if !known_type(kind) => Ok(Err(Code::InvalidDeviceName)),
        None if is_wave_name(file) => Ok(Ok(())),
        Some(_) | None => Err(unsupported(api, MciCase::DeviceTypeOrEmptyName)),
    }
}

/// 再生を始める。知らせと終わりまでの待ちを一緒に求めたものは測っていない。
///
/// # 契約
/// - 拒む: 知らせと待ちの両方は `Unsupported`、[`mciwave::play`] の拒むもの
/// - 後: [`mciwave::play`] の答え @test(sake::guests mciwave::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 鳴らし始めた後で止まる
#[flux_rs::spec(fn(&mut Ctx<Winmm>, &str, u32, Reach, Option<Hwnd>, bool) -> Result<Result<(), Code>, End>)]
pub(super) fn play(ctx: &mut Ctx<'_, '_, Winmm>, api: &'static str, id: u32, reach: Reach, notify: Option<Hwnd>, wait: bool) -> Result<Result<(), Code>, End> {
    if wait && notify.is_some() {
        return Err(unsupported(api, WinmmCase::UnmeasuredMciNotify));
    }
    mciwave::play(ctx, id, reach, notify)
}
