//! kernel32 の CompareStringA。
//!
//! Windows 実機 (guest/krkrboot.golden) で測った規則: LOCALE_USER_DEFAULT で、比べ方が 0 か NORM_IGNORECASE なら、同じ
//! バイトの列 (長さを渡す・-1 で終わりの 0 まで・空) は CSTR_EQUAL。プロセスで最初の呼び出しは最後のエラーを 0
//! (ERROR_SUCCESS) にし、それより後の呼び出しは変えない。違う列の並びの順は、Windows の並べ方の重みを実機で
//! 測るまで扱わない。

use crate::win::api::{Api, At, api, unsupported};
use crate::win::error::WinError;
use crate::win::{Env, Reply, Windows};
use crate::win::kernel32::codepage::{Length, read_bytes};
use crate::end::End;

/// 文字列を比べる関数。
pub static APIS: [Api; 1] = [
    api!("kernel32", "CompareStringA", compare_string_a),
];

/// LOCALE_USER_DEFAULT。
const LOCALE_USER_DEFAULT: u32 = 0x0400;
/// NORM_IGNORECASE。
const NORM_IGNORECASE: u32 = 0x1;
/// 同じ (CSTR_EQUAL)。
const CSTR_EQUAL: u32 = 2;

/// 並べ方の準備 (プロセスで最初の CompareStringA が最後のエラーを 0 にする、guest/krkrboot.golden の compare.same)。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Sorting {
    /// まだ比べていない。
    #[default]
    Unready,
    /// 一度比べた。
    Ready,
}

/// 比べる長さの引数。
///
/// # 契約
/// - 前: なし
/// - 拒む: -1 より小さい長さは `Unsupported`
/// - 後: -1 は終わりの 0 まで、0 以上はその数 @test(the_krkrboot_scenario_translated_matches_windows)
fn length(value: u32) -> Result<Length, End> {
    match value.cast_signed() {
        -1 => Ok(Length::Terminated),
        count if count >= 0 => Ok(Length::Counted(value)),
        _ => Err(unsupported("CompareStringA", "-1 より小さい長さ")),
    }
}

/// 比べる文字列 (終わりの 0 は含めない)。
///
/// # 契約
/// - 前: なし
/// - 拒む: 読めなければ `Unsupported`
/// - 後: `len` のバイト (-1 なら終わりの 0 の前まで) @test(the_krkrboot_scenario_translated_matches_windows)
/// - 変える: env
/// - 失敗: 変えうる env — 読むために借りる。ゲストの状態は変えない
fn text(win: &Windows, env: &mut Env<'_>, at: u32, len: u32) -> Result<Vec<u8>, End> {
    let len = length(len)?;
    let mut bytes = read_bytes(win.core.process, env, at, len)?.ok_or(unsupported("CompareStringA", "読めない文字列"))?;
    if let Length::Terminated = len {
        bytes.pop();
    }
    Ok(bytes)
}

/// # 契約
/// - 前: なし
/// - 拒む: LOCALE_USER_DEFAULT の他の地域、0・NORM_IGNORECASE の他の比べ方、-1 より小さい長さ、読めない文字列、違うバイトの列は `Unsupported`
/// - 後: 同じバイトの列なら CSTR_EQUAL。プロセスで最初の呼び出しなら最後のエラーを 0 にする (guest/krkrboot.golden の compare.*) @test(the_krkrboot_scenario_translated_matches_windows)
/// - 変える: env, win
/// - 失敗: 変えうる env, win — 最後のエラーを書く途中で止まる
fn compare_string_a(win: &mut Windows, env: &mut Env<'_>, at: At, [locale, flags, first, first_len, second, second_len]: [u32; 6]) -> Result<Reply, End> {
    const API: &str = "CompareStringA";
    if locale != LOCALE_USER_DEFAULT {
        return Err(unsupported(API, "LOCALE_USER_DEFAULT の他の地域"));
    }
    if flags & !NORM_IGNORECASE != 0 {
        return Err(unsupported(API, "0・NORM_IGNORECASE の他の比べ方"));
    }
    if text(win, env, first, first_len)? != text(win, env, second, second_len)? {
        return Err(unsupported(API, "違うバイトの列"));
    }
    if win.kernel32.sorting == Sorting::Unready {
        win.kernel32.sorting = Sorting::Ready;
        win.set_last_error(env, at.thread, WinError::SUCCESS)?;
    }
    Ok(Reply::Return(CSTR_EQUAL))
}
