//! winmm の MCI の、文字列の命令 ([`super::mcistring`]) と構造体の命令 ([`super::mcicommand`]) が分け合うものと、装置の番号
//! (`mciGetDeviceIDA`・`mciGetDeviceIDW`)。
//!
//! 装置は WAVE ([`super::mciwave`]) と動画 ([`super::mcimovie`])。番号は両方で分け合い、最も小さい空いている数を使う。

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
use sake_winmm_core::table;
pub(super) use sake_winmm_core::mci::{ALL_DEVICES, MciCase, WAVEAUDIO};
use sake_winmm_core::mci::{Naming, mci_get_device_id_a, mci_get_device_id_w};
use super::mciwave;

/// 装置の番号の関数。
pub static APIS: [Api; 2] = [
    api!(Winmm, "mciGetDeviceIDA", pure(naming) mci_get_device_id_a, loads Unmeasured),
    api!(Winmm, "mciGetDeviceIDW", pure(naming) mci_get_device_id_w, loads Unmeasured),
];


/// 装置を探す関数の借りる状態。
fn naming<'a>(ctx: &'a mut Ctx<'_, '_, Winmm>) -> Naming<'a> {
    let process = ctx.process();
    let thread = ctx.thread();
    let (winmm, core, env) = ctx.parts();
    Naming { guest: sake::win::step::Guest::new(env, process), devices: &winmm.decks, thread, code_page: core.code_page }
}

pub use sake_winmm_core::table::Mci;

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
    table::lowest_free(|id| winmm.decks.open(id), &winmm.movies).ok_or(state("MCI の装置の番号が尽きた"))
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

/// 再生を始める。知らせと終わりまでの待ちを一緒に求めたものは測っていない。
///
/// # 契約
/// - 拒む: 知らせと待ちの両方は `Unsupported`、[`mciwave::play`] の拒むもの
/// - 後: [`mciwave::play`] の答え @test(sake::guests mciwave::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 鳴らし始めた後で止まる
#[flux_rs::spec(fn(&mut Ctx<Winmm>, &str, u32, Reach, Option<Hwnd>, bool) -> Result<Result<(), Code>, End>)]
pub(super) fn play(ctx: &mut Ctx<'_, '_, Winmm>, api: &'static str, id: u32, reach: Reach, notify: Option<Hwnd>, wait: bool) -> Result<Result<(), Code>, End> {
    if wait && notify.is_some() {
        return Err(unsupported(api, MciCase::UnmeasuredMciNotify));
    }
    mciwave::play(ctx, id, reach, notify)
}
