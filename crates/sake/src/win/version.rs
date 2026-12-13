//! OS の版 (kernel32 の `GetVersionExA`・`GetVersion`)。
//!
//! 互換の宣言 (manifest の supportedOS) の無い実行ファイルに Windows 8 以後の Windows が見せる版
//! 6.2.9200 (Windows 8) を返す (sake は実行ファイルの manifest を読まない。guest/version.golden)。

use super::api::{Api, At, TRUE, api, unsupported};
use super::error::WinError;
use super::{Env, Reply, Windows};
use crate::end::End;
use crate::guest::Va;

/// OS の版の関数。
pub static APIS: [Api; 2] = [
    api!("kernel32", "GetVersionExA", get_version_ex_a, 1),
    api!("kernel32", "GetVersion", get_version, 0),
];

/// OSVERSIONINFOA の大きさ。
const OSVERSIONINFOA_LEN: u32 = 148;
/// OSVERSIONINFOEXA の大きさ。
const OSVERSIONINFOEXA_LEN: u32 = 156;
/// 版 (major・minor・build) と VER_PLATFORM_WIN32_NT。
const VERSION: [u32; 4] = [6, 2, 9200, 2];

/// # 契約
/// - 前: なし
/// - 拒む: OSVERSIONINFOEXA は `Unsupported`
/// - 後: 大きさが OSVERSIONINFOA なら版 6.2.9200 と VER_PLATFORM_WIN32_NT と空の szCSDVersion (先頭の 0 の一バイトだけ) を書いて TRUE、他の大きさは FALSE と ERROR_INSUFFICIENT_BUFFER。読めない大きさは access violation、書けない出力は FALSE と ERROR_INSUFFICIENT_BUFFER @test(sake::version version::the_default_host_matches_windows)
/// - 変える: env, win
/// - 失敗: 変えうる env — 書くか最後のエラーを書く途中で止まる
fn get_version_ex_a(win: &mut Windows, env: &mut Env<'_>, at: At, [info]: [u32; 1]) -> Result<Reply, End> {
    const API: &str = "GetVersionExA";
    // 実機は場所を検証しない — NULL でも access violation (membad プローブの verex.null)。
    let size = match crate::win::api::read_bytes::<4>(win, env, at, info)? {
        Ok(bytes) => u32::from_le_bytes(bytes),
        Err(reply) => return Ok(reply),
    };
    if size == OSVERSIONINFOEXA_LEN {
        return Err(unsupported(API, "OSVERSIONINFOEXA"));
    }
    if size != OSVERSIONINFOA_LEN {
        return win.fail(env, at.thread, WinError::INSUFFICIENT_BUFFER, 0);
    }
    let mut bytes: Vec<u8> = VERSION.iter().flat_map(|word| word.to_le_bytes()).collect();
    // Windows 実機は szCSDVersion の先頭の 0 の一バイトだけを書き、残りの 127 バイトは変えない。
    bytes.push(0);
    // 実機は書けない出力を ERROR_INSUFFICIENT_BUFFER で FALSE とする (membad プローブの verex.out_ro)。
    if env.mem(win.process, |mem| mem.write(Va::new(info).wrapping_add(4), &bytes))?.is_err() {
        return win.fail(env, at.thread, WinError::INSUFFICIENT_BUFFER, 0);
    }
    Ok(Reply::Return(TRUE))
}

/// GetVersion の値: 下位の語の下位のバイトに major、上位のバイトに minor、上位の語にビルド番号
/// (VER_PLATFORM_WIN32_NT なので最上位のビットは 0)。
///
/// # 契約
/// - 前: なし
/// - 後: [`VERSION`] の major・minor・build を詰めた値
const fn packed_version() -> u32 {
    let [major, minor, build, _] = VERSION;
    (build << 16) | (minor << 8) | major
}

/// # 契約
/// - 前: なし
/// - 拒む: なし
/// - 後: GetVersionExA と同じ版 6.2.9200 を詰めた 0x23F00206 を返し、最後のエラーを変えない @test(sake::version version::the_default_host_matches_windows)
/// - 変える: なし
fn get_version(_: &mut Windows, _: &mut Env<'_>, _: At, []: [u32; 0]) -> Result<Reply, End> {
    Ok(Reply::Return(packed_version()))
}
