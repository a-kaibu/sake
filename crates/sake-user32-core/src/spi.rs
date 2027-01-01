//! SystemParametersInfoA と SystemParametersInfoW。
//!
//! 全て Windows 実機 (guest/spi.golden、1252 の CI の画面) で測った。単純な操作の答え・最後のエラー・書くバイトと
//! 構造の中身の表は build.rs が guest/spi.golden から作る (build/spi.rs)。測った規則:
//! - プロセスで最初の SystemParametersInfoA は最後のエラーを 0 にする。この準備は GetSystemMetrics の最初の呼び出しと共にする
//!   (guest/spifirst.c。吉里吉里2 と同じ前置きで先に GetSystemMetrics を呼べば 0 にしない、guest/spi.c)。最初の
//!   SPI_GETNONCLIENTMETRICS も 0 にし、これは最初の SM_CXSIZE と同じ準備 ([`Preparation`])。
//! - SPI_GETNONCLIENTMETRICS は uiParam を見ず、cbSize 344 と 340 (iPaddedBorderWidth の無い形) の中身を書く。cbSize が
//!   0 か 100 か、出力先が NULL なら何も書かず、最後のエラーを変えずに FALSE。
//! - SPI_GETICONTITLELOGFONT は uiParam 0 でも 60 でも LOGFONTA を書く。
//! - 無い操作 (0x7FFF) と 0x78・0x7A・0x7C は ERROR_CALL_NOT_IMPLEMENTED、0x5C は ERROR_INVALID_PARAMETER で FALSE。
//!   0x12 は 0 を書いて ERROR_INVALID_SPI_VALUE で FALSE。
//! - SPI_GETANIMATION (guest/spianim.c) は cbSize 8 と uiParam 8 だけ ANIMATIONINFO を書いて TRUE。cbSize 8 で uiParam が他
//!   (Delphi の VCL の 0 など) なら iMinAnimate を 0 にして FALSE、cbSize が他か出力先が NULL なら何も書かずに FALSE。どれも
//!   最後のエラーを変えない。
//! - 読む操作に fWinIni (SPIF_UPDATEINIFILE | SPIF_SENDCHANGE) を付けると、同じ値を書いて最後のエラーを変えずに FALSE。
//! - スクリーンセーバーの設定 (guest/spisaver.golden、[`rules::saver`]) は他と違う。SPI_GETSCREENSAVEACTIVE はどの fWinIni でも TRUE。
//!   SPI_SETSCREENSAVEACTIVE は受けて TRUE を返すが、スクリーンセーバーの選ばれていない機械では読む値は 0 のまま変わらず、
//!   SPIF_SENDCHANGE を付けても呼んだスレッドのウィンドウに WM_SETTINGCHANGE は届かない。
//! - SystemParametersInfoW (guest/spiw.c・spifirstw.c・spiworkw.c) は A 版と同じ形で、違うのは LOGFONTW を含む構造 (NONCLIENTMETRICSW は
//!   504 と 500 を受け、344 は断る) と、操作 0x6E の答え (0) だけ。


use sake_host::screen::Screen;
use sake_kernel32_core::encoding::Encoding;
use sake_winapi::args::{Flags, Number};
use sake_winapi::error::WinError;
use sake_winapi::guest::{Guest, Va};
use sake_winapi::step::{Answer, Halt};

use crate::accesskeys::{self, AccessKeys};
use crate::cases::User32Case;

mod answer;
mod once;
pub mod rules;
mod tables;
#[cfg(test)]
mod tests;

pub use once::{Once, Preparation};
pub use tables::{Structures, area, structures, work_area};

use answer::{NONCLIENT, Outcome, flagged, saver_answer};
use rules::{BorderForm, SAVER_GET, SaverCall, saver};
use tables::SPI_FIRST;

/// SystemParametersInfo が借りる状態と、呼んだプログラムのメモリ。
pub struct View<'a> {
    /// GetSystemMetrics と共にする準備。
    pub once: &'a mut dyn Preparation,
    /// キー操作の補助の設定。
    pub access: &'a mut AccessKeys,
    /// 画面 (作業の領域を決める)。
    pub screen: Screen,
    /// 実行ファイルの版の枠の形 (4.0 より古ければ扱わない使い方)。
    pub borders: Result<BorderForm, User32Case>,
    /// 呼んだプログラムのメモリ。
    pub guest: Guest<'a>,
}

/// SystemParametersInfo の引数。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Request {
    /// 呼ばれた版。
    pub encoding: Encoding,
    /// 操作 (SPI_*)。
    pub action: u32,
    /// uiParam。
    pub param: u32,
    /// pvParam。
    pub out: Va,
    /// fWinIni。
    pub flags: u32,
}

/// 扱わない使い方 `case` で止める。
fn refused(case: User32Case) -> Halt {
    Halt::Refused(case.into())
}

/// 答えを出力先へ書く。書けない出力先は扱わない使い方。
fn store(guest: &mut Guest<'_>, out: Va, outcome: &Outcome) -> Result<(), Halt> {
    let bytes: Vec<u8> = outcome.words.iter().flat_map(|word| word.to_le_bytes()).collect();
    if bytes.is_empty() {
        return Ok(());
    }
    match guest.write(Va::new(crate::masks::Rva { base: out.get(), offset: outcome.offset }.address()), &bytes) {
        Err(Halt::Fault(_)) => Err(refused(User32Case::UnwritableOut)),
        written => written,
    }
}

/// 引数の版の SystemParametersInfo。
///
/// # 契約
/// - 拒む: [`rules::saver`] と [`flagged`] の拒むもの、プロセスで最初の呼び出しが測っていない操作か user32 の測っていない関数の後。
///   スクリーンセーバーの設定の規則と、キー操作の補助・スクリーンセーバーを最初に呼ぶときは A 版だけを測った
/// - 後: 答えの語を書き、成否を返す。プロセスで最初の呼び出しと、最初の SPI_GETNONCLIENTMETRICS は最後のエラーを 0 にする @test(the_first_call_clears_the_last_error) @test(sake::translated guest::spi::the_translated_run_matches_windows) @test(sake::guests spiw::the_default_host_matches_windows) @test(sake::guests spifirstw::the_default_host_matches_windows) @test(sake::guests spiworkw::the_default_host_matches_windows)
pub fn system_parameters_info(mut view: View<'_>, request: Request) -> Result<Answer, Halt> {
    let Request { encoding, action, param, out, flags } = request;
    let screen_saver = match encoding {
        Encoding::Ansi => saver(SaverCall { action, param, null: out.get() == 0, flags }).map_err(refused)?,
        Encoding::Wide => None,
    };
    let outcome = match screen_saver {
        Some(saver) => saver_answer(&mut view, saver)?,
        None => flagged(&mut view, request)?,
    };
    let measured_first = SPI_FIRST.contains(&action) || (encoding == Encoding::Ansi && (accesskeys::FIRST.contains(&action) || action == SAVER_GET));
    let called = match view.once.called() {
        Once::Pending if measured_first && outcome.ok && outcome.error.is_none() => true,
        Once::Pending => return Err(refused(User32Case::FirstCallUnmeasuredAction)),
        Once::Unknown => return Err(refused(User32Case::FirstCallAfterUnmeasured)),
        Once::Done => false,
    };
    let nonclient = match (view.once.sized(), action == NONCLIENT && outcome.ok) {
        (Once::Pending, true) => true,
        (Once::Unknown, true) => return Err(refused(User32Case::FirstNonClientMetricsAfterUnmeasured)),
        (Once::Pending | Once::Unknown | Once::Done, false) | (Once::Done, true) => false,
    };
    store(&mut view.guest, out, &outcome)?;
    view.once.done(nonclient);
    let value = u32::from(outcome.ok);
    Ok(match (called || nonclient, outcome.error) {
        (true, _) => Answer::fail(WinError::SUCCESS, value),
        (false, Some(error)) => Answer::fail(error, value),
        (false, None) => Answer::new(value),
    })
}

/// SystemParametersInfoA。
///
/// # Errors
/// [`system_parameters_info`] の拒むもの。
///
/// # 契約
/// - 後: A 版の答え @test(sake::translated guest::spi::the_translated_run_matches_windows)
pub fn system_parameters_info_a(view: View<'_>, (action, param, out, flags): (Flags, Number, Va, Flags)) -> Result<Answer, Halt> {
    system_parameters_info(view, Request { encoding: Encoding::Ansi, action: action.0, param: param.0, out, flags: flags.0 })
}

/// SystemParametersInfoW。
///
/// # Errors
/// [`system_parameters_info`] の拒むもの。
///
/// # 契約
/// - 後: W 版の答え @test(sake::guests spiw::the_default_host_matches_windows)
pub fn system_parameters_info_w(view: View<'_>, (action, param, out, flags): (Flags, Number, Va, Flags)) -> Result<Answer, Halt> {
    system_parameters_info(view, Request { encoding: Encoding::Wide, action: action.0, param: param.0, out, flags: flags.0 })
}
