//! OS の版 (kernel32 の `GetVersionExA`・`GetVersion`)。
//!
//! 互換の宣言 (manifest の supportedOS) の無い実行ファイルに Windows 8 以後の Windows が見せる版
//! 6.2.9200 (Windows 8) を返す (sake は実行ファイルの manifest を読まない。guest/version.golden)。

use crate::win::cases::Kernel32Case;
use crate::win::abi::{self, Guest};
use crate::win::api::{Api, TRUE, api, unsupported};
use crate::win::error::WinError;
use crate::win::Reply;
use crate::end::End;
use crate::guest::Va;
use crate::win::ctx::Ctx;
use crate::win::kernel32::Kernel32;

/// OS の版の関数。
pub static APIS: [Api; 2] = [
    api!(Kernel32, "GetVersionExA", get_version_ex_a),
    api!(Kernel32, "GetVersion", get_version),
];

/// OSVERSIONINFOA の大きさ。
const OSVERSIONINFOA_LEN: u32 = 148;
/// OSVERSIONINFOEXA の大きさ。
const OSVERSIONINFOEXA_LEN: u32 = 156;
/// 版 (major・minor・build) と VER_PLATFORM_WIN32_NT。
const VERSION: [u32; 4] = [6, 2, 9200, 2];
/// OSVERSIONINFOEXA の szCSDVersion の後ろの欄の場所。
const EX_TAIL_AT: u32 = 148;
/// VER_SUITE_SINGLEUSERTS | VER_SUITE_PERSONAL (Windows 11 Home の 808 の値。guest/versionex.golden の suite)。
const SUITE_MASK: u16 = 0x0300;
/// VER_NT_WORKSTATION。
const PRODUCT_WORKSTATION: u8 = 1;

/// OSVERSIONINFOEXA の szCSDVersion の後ろの 8 バイト: wServicePackMajor・wServicePackMinor (ともに 0)、wSuiteMask、
/// wProductType、wReserved (0)。
///
/// # 契約
/// - 後: サービスパック 0.0、wSuiteMask 0x300、wProductType 1 (VER_NT_WORKSTATION)、wReserved 0 (guest/versionex.golden の sp・suite・product・reserved) @test(sake::guests versionex::the_default_host_matches_windows) @kani(version_ex_tail)
///
/// 篩型で絞らない: 引数が無い
#[flux_rs::spec(fn() -> [u8; 8])]
const fn ex_tail() -> [u8; 8] {
    let [suite_low, suite_high] = SUITE_MASK.to_le_bytes();
    [0, 0, 0, 0, suite_low, suite_high, PRODUCT_WORKSTATION, 0]
}

/// # 契約
/// - 拒む: 読めないか書けない場所は `Unsupported`
/// - 後: 大きさが OSVERSIONINFOA か OSVERSIONINFOEXA なら版 6.2.9200 と VER_PLATFORM_WIN32_NT と空の szCSDVersion (先頭の 0 の一バイトだけ) を書いて TRUE で最後のエラーを変えない。OSVERSIONINFOEXA は加えて [`ex_tail`] を書く (構造の後ろは書かない)。他の大きさは FALSE と ERROR_INSUFFICIENT_BUFFER @test(sake::guests version::the_default_host_matches_windows) @test(sake::guests versionex::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書くか最後のエラーを書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, (u32,)) -> Result<Reply, End>)]
fn get_version_ex_a(ctx: &mut Ctx<'_, '_, Kernel32>, (info,): (u32,)) -> Result<Reply, End> {
    const API: &str = "GetVersionExA";
    let size = abi::read_value::<u32>(ctx.process(), ctx.env(), Va::new(info)).or_fault()?.map_err(|_| unsupported(API, Kernel32Case::UnreadablePlace))?;
    if size != OSVERSIONINFOA_LEN && size != OSVERSIONINFOEXA_LEN {
        return ctx.fail(WinError::INSUFFICIENT_BUFFER, 0);
    }
    let mut bytes: Vec<u8> = VERSION.iter().flat_map(|word| word.to_le_bytes()).collect();
    // Windows 実機は szCSDVersion の先頭の 0 の一バイトだけを書き、残りの 127 バイトは変えない。
    bytes.push(0);
    abi::write_bytes(ctx.process(), ctx.env(), Va::new(info).wrapping_add(4), &bytes).or_fault()?.map_err(|_| unsupported(API, Kernel32Case::UnwritablePlace))?;
    if size == OSVERSIONINFOEXA_LEN {
        abi::write_bytes(ctx.process(), ctx.env(), Va::new(info).wrapping_add(EX_TAIL_AT), &ex_tail()).or_fault()?.map_err(|_| unsupported(API, Kernel32Case::UnwritablePlace))?;
    }
    Ok(Reply::Return(TRUE))
}

/// GetVersion の値: 下位の語の下位のバイトに major、上位のバイトに minor、上位の語にビルド番号
/// (VER_PLATFORM_WIN32_NT なので最上位のビットは 0)。
///
/// # 契約
/// - 後: [`VERSION`] の major・minor・build を詰めた値
///
/// 篩型で絞らない: 語はどの値でも (読み書きするか返すだけ)
#[flux_rs::spec(fn() -> u32)]
const fn packed_version() -> u32 {
    let [major, minor, build, _] = VERSION;
    (build << 16) | (minor << 8) | major
}

/// # 契約
/// - 拒む: なし
/// - 後: GetVersionExA と同じ版 6.2.9200 を詰めた 0x23F00206 を返し、最後のエラーを変えない @test(sake::guests version::the_default_host_matches_windows)
/// - 変える: なし
const fn get_version(_: &mut Ctx<'_, '_, Kernel32>, (): ()) -> Result<Reply, End> {
    Ok(Reply::Return(packed_version()))
}

#[cfg(kani)]
mod proofs;
