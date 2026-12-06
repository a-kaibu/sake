//! user32 の SystemParametersInfoA (読む操作)。
//!
//! 全て Windows 実機 (guest/spi.golden、1252 の CI の画面) で測った。単純な操作の答え・最後のエラー・書くバイトと
//! 構造の中身の表は build.rs が guest/spi.golden から作る (build/spi.rs)。測った規則:
//! - プロセスで最初の SystemParametersInfoA は最後のエラーを 0 にする (スレッドごとではない。前に user32 の他の関数を
//!   呼んでいないか、吉里吉里2 と同じ前置き [`MEASURED_PREFIX`] だけなら)。プロセスで最初の SPI_GETNONCLIENTMETRICS も 0 にする。
//! - SPI_GETNONCLIENTMETRICS は uiParam を見ず、cbSize 344 と 340 (iPaddedBorderWidth の無い形) の中身を書く。cbSize が
//!   0 か 100 か、出力先が NULL なら何も書かず、最後のエラーを変えずに FALSE。
//! - SPI_GETICONTITLELOGFONT は uiParam 0 でも 60 でも LOGFONTA を書く。
//! - 無い操作 (0x7FFF) と 0x78・0x7A・0x7C は ERROR_CALL_NOT_IMPLEMENTED、0x5C は ERROR_INVALID_PARAMETER で FALSE。
//!   0x12 は 0 を書いて ERROR_INVALID_SPI_VALUE で FALSE。
//! - 読む操作に fWinIni (SPIF_UPDATEINIFILE | SPIF_SENDCHANGE) を付けると、同じ値を書いて最後のエラーを変えずに FALSE。

use super::frame::Once;
use crate::end::End;
use crate::win::api::{Api, At, api, read_bytes, unsupported, write_guest};
use crate::win::error::WinError;
use crate::win::{Env, Reply, Windows};

/// SystemParametersInfoA。
pub static APIS: [Api; 1] = [
    api!("user32", "SystemParametersInfoA", system_parameters_info_a, 4),
];

/// 単純な操作の測った結果。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Simple {
    /// 操作 (SPI_GET*)。
    action: u32,
    /// TRUE を返すか。
    ok: bool,
    /// 最後のエラー (`None` は変えない)。
    error: Option<WinError>,
    /// 出力先の先頭から書く語。
    words: &'static [u32],
}

include!(concat!(env!("OUT_DIR"), "/spi_table.rs"));

/// SPI_GETICONTITLELOGFONT。
const ICON_TITLE_LOGFONT: u32 = 0x1F;
/// SPI_GETNONCLIENTMETRICS。
const NONCLIENT: u32 = 0x29;
/// SPI_GETMINIMIZEDMETRICS。
const MINIMIZED: u32 = 0x2B;
/// SPI_GETICONMETRICS。
const ICON: u32 = 0x2D;
/// SPI_GETANIMATION。
const ANIMATION: u32 = 0x48;
/// 測った、何も書かずに失敗する NONCLIENTMETRICSA の cbSize。
const NONCLIENT_REFUSED: [u32; 2] = [0, 100];
/// guest/spi.c の iconfont の行の uiParam。
const ICON_TITLE_PARAMS: [u32; 2] = [0, 60];

/// プロセスで最初の SystemParametersInfoA の前に呼んでも、それが最後のエラーを 0 にすることを測った user32 の関数
/// (guest/spi.c の前置き。吉里吉里2 と同じ)。
const MEASURED_PREFIX: [&str; 6] = ["GetKeyboardType", "LoadStringA", "GetSystemMetrics", "GetDC", "ReleaseDC", "LoadIconA"];

/// プロセスで一度だけ最後のエラーを 0 にする呼び出しの状態。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct SpiOnce {
    /// プロセスで最初の SystemParametersInfoA。
    called: Once,
    /// プロセスで最初の SPI_GETNONCLIENTMETRICS。
    nonclient: Once,
}

impl SpiOnce {
    /// user32 の関数 `name` を呼ぶ前に、まだ起きていない準備を、測っていない関数の後なら `Unknown` にする。
    ///
    /// # 契約
    /// - 前: なし
    /// - 後: `name` が SystemParametersInfoA か測った前置きなら変えない。他の関数なら `Pending` の準備を `Unknown` にする @test(the_spi_scenario_translated_matches_windows)
    /// - 変える: self
    pub fn saw(&mut self, name: &str) {
        if name == "SystemParametersInfoA" || MEASURED_PREFIX.contains(&name) {
            return;
        }
        for once in [&mut self.called, &mut self.nonclient] {
            if *once == Once::Pending {
                *once = Once::Unknown;
            }
        }
    }
}

/// 操作の答え: 出力先の `offset` バイト目から書く語と、成否と最後のエラー。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Answer {
    offset: u32,
    words: &'static [u32],
    ok: bool,
    error: Option<WinError>,
}

/// 書かずに最後のエラーを変えない FALSE。
const REFUSED: Answer = Answer { offset: 0, words: &[], ok: false, error: None };

/// cbSize で始まる構造を書く答え (cbSize の後ろから)。
///
/// # 契約
/// - 前: なし
/// - 拒む: なし
/// - 後: `words` の 2 語目からを 4 バイト目から書いて TRUE
fn sized(words: &'static [u32]) -> Answer {
    Answer { offset: 4, words: words.get(1..).unwrap_or(&[]), ok: true, error: None }
}

/// # 契約
/// - 前: なし
/// - 拒む: 読めない出力先なら `End`
/// - 後: 出力先の最初の 4 バイト (cbSize)
/// - 変える: env
/// - 失敗: 変えうる env — 読む途中で止まる
fn read_size(win: &Windows, env: &mut Env<'_>, at: At, out: u32) -> Result<u32, End> {
    match read_bytes::<4>(win, env, at, out)? {
        Ok(bytes) => Ok(u32::from_le_bytes(bytes)),
        Err(_) => Err(unsupported("SystemParametersInfoA", "読めない構造の出力先")),
    }
}

/// cbSize と uiParam が構造の大きさの、決まった大きさの構造の答え。
///
/// # 契約
/// - 前: なし
/// - 拒む: uiParam か cbSize が `words` の大きさでないか、読めない出力先なら `End`
/// - 後: [`sized`] の答え @test(the_spi_scenario_translated_matches_windows)
/// - 変える: env
/// - 失敗: 変えうる env — cbSize を読む途中で止まる
fn fixed(win: &Windows, env: &mut Env<'_>, at: At, param: u32, out: u32, words: &'static [u32]) -> Result<Answer, End> {
    let size = u32::try_from(words.len().saturating_mul(4)).unwrap_or(0);
    if param != size || read_size(win, env, at, out)? != size {
        return Err(unsupported("SystemParametersInfoA", "測っていない構造の uiParam か cbSize"));
    }
    Ok(sized(words))
}

/// 操作の答えを決める。
///
/// # 契約
/// - 前: なし
/// - 拒む: 測っていない操作・uiParam・cbSize・NULL の出力先、読めない出力先なら `End`
/// - 後: モジュールの説明の規則の答え @test(the_spi_scenario_translated_matches_windows)
/// - 変える: env
/// - 失敗: 変えうる env — cbSize を読む途中で止まる
fn answer(win: &Windows, env: &mut Env<'_>, at: At, action: u32, param: u32, out: u32) -> Result<Answer, End> {
    const API: &str = "SystemParametersInfoA";
    match action {
        NONCLIENT if out == 0 => Ok(REFUSED),
        NONCLIENT => match read_size(win, env, at, out)? {
            344 => Ok(sized(&NONCLIENT_METRICS)),
            340 => Ok(sized(NONCLIENT_METRICS.get(..85).unwrap_or(&[]))),
            size if NONCLIENT_REFUSED.contains(&size) => Ok(REFUSED),
            _ => Err(unsupported(API, "測っていない NONCLIENTMETRICSA の cbSize")),
        },
        ICON_TITLE_LOGFONT if out != 0 && ICON_TITLE_PARAMS.contains(&param) => Ok(Answer { offset: 0, words: &ICON_TITLE_FONT, ok: true, error: None }),
        ICON if out != 0 => fixed(win, env, at, param, out, &ICON_METRICS),
        MINIMIZED if out != 0 => fixed(win, env, at, param, out, &MINIMIZED_METRICS),
        ANIMATION if out != 0 => fixed(win, env, at, param, out, &ANIMATION_INFO),
        ICON_TITLE_LOGFONT | ICON | MINIMIZED | ANIMATION => Err(unsupported(API, "測っていない構造の操作の呼び方")),
        _ => {
            let Some(simple) = SPI_SIMPLE.iter().find(|simple| simple.action == action) else {
                return Err(unsupported(API, "測っていない操作"));
            };
            if param != 0 && !SPI_PARAMS.contains(&(action, param)) {
                return Err(unsupported(API, "測っていない uiParam"));
            }
            if out == 0 {
                let Some(&(_, error)) = SPI_NULLS.iter().find(|(measured, _)| *measured == action) else {
                    return Err(unsupported(API, "測っていない NULL の出力先"));
                };
                return Ok(Answer { offset: 0, words: &[], ok: false, error: Some(error) });
            }
            Ok(Answer { offset: 0, words: simple.words, ok: simple.ok, error: simple.error })
        }
    }
}

/// SystemParametersInfoA。
///
/// # 契約
/// - 前: なし
/// - 拒む: 測っていない fWinIni、[`answer`] の拒むもの、プロセスで最初の呼び出しが測っていない操作か user32 の測っていない関数の後なら `End`
/// - 後: 答えの語を書き、成否を返す。プロセスで最初の呼び出しと、最初の SPI_GETNONCLIENTMETRICS は最後のエラーを 0 にする @test(the_spi_scenario_translated_matches_windows)
/// - 変える: env, win, win.user
/// - 失敗: 変えうる env — 語か最後のエラーを書く途中で止まる
fn system_parameters_info_a(win: &mut Windows, env: &mut Env<'_>, at: At, [action, param, out, flags]: [u32; 4]) -> Result<Reply, End> {
    const API: &str = "SystemParametersInfoA";
    let mut answer = answer(win, env, at, action, param, out)?;
    if flags != 0 {
        let Some(&(_, _, ok)) = SPI_FLAGS.iter().find(|&&(measured, value, _)| measured == action && value == flags) else {
            return Err(unsupported(API, "測っていない fWinIni"));
        };
        if answer.error.is_some() || !answer.ok {
            return Err(unsupported(API, "失敗する操作の 0 でない fWinIni"));
        }
        answer.ok = ok;
    }
    let once = win.user.spi;
    let called = match once.called {
        Once::Pending if SPI_FIRST.contains(&action) && answer.ok && answer.error.is_none() => true,
        Once::Pending => return Err(unsupported(API, "測っていない操作のプロセスで最初の呼び出し")),
        Once::Unknown => return Err(unsupported(API, "測っていない user32 の関数の後の、プロセスで最初の呼び出し")),
        Once::Done => false,
    };
    let nonclient = match (once.nonclient, action == NONCLIENT && answer.ok) {
        (Once::Pending, true) => true,
        (Once::Unknown, true) => return Err(unsupported(API, "測っていない user32 の関数の後の、最初の SPI_GETNONCLIENTMETRICS")),
        (Once::Pending | Once::Unknown | Once::Done, false) | (Once::Done, true) => false,
    };
    let bytes: Vec<u8> = answer.words.iter().flat_map(|word| word.to_le_bytes()).collect();
    if !bytes.is_empty() && write_guest(win, env, at, out.wrapping_add(answer.offset), &bytes)?.is_err() {
        return Err(unsupported(API, "書けない出力先"));
    }
    win.user.spi.called = Once::Done;
    if nonclient {
        win.user.spi.nonclient = Once::Done;
    }
    let value = u32::from(answer.ok);
    match (called || nonclient, answer.error) {
        (true, _) => win.fail(env, at.thread, WinError::SUCCESS, value),
        (false, Some(error)) => win.fail(env, at.thread, error, value),
        (false, None) => Ok(Reply::Return(value)),
    }
}
