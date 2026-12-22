//! OS の版 (kernel32 の `GetVersionExA`・`GetVersionExW`・`GetVersion`)。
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
pub static APIS: [Api; 3] = [
    api!(Kernel32, "GetVersionExA", get_version_ex_a),
    api!(Kernel32, "GetVersionExW", get_version_ex_w),
    api!(Kernel32, "GetVersion", get_version),
];

/// OSVERSIONINFO の文字の幅ごとの大きさ。
#[derive(Clone, Copy)]
struct Form {
    /// OSVERSIONINFOA・OSVERSIONINFOW の大きさ。szCSDVersion の終わりで、EX の構造の後ろの欄の場所。
    plain: u32,
    /// OSVERSIONINFOEXA・OSVERSIONINFOEXW の大きさ。
    ex: u32,
    /// 空の szCSDVersion (終わりの 0 の一文字)。
    empty: &'static [u8],
}

/// szCSDVersion の後ろの欄。
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Tail {
    /// OSVERSIONINFO には無い。
    Absent,
    /// OSVERSIONINFOEX の先頭からの場所。
    At(u32),
}

impl Form {
    /// 大きさ `size` の構造の、szCSDVersion の後ろの欄の場所。
    ///
    /// # 契約
    /// - 拒む: 二つのどちらの大きさでもなければ `None` (GetVersionEx は ERROR_INSUFFICIENT_BUFFER)
    /// - 後: OSVERSIONINFO なら後ろの欄が無く `Tail::Absent`、OSVERSIONINFOEX なら場所 @kani(version_structure_sizes) @test(sake::guests wideenv::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 大きさはゲストの値で、u32 の全ての値をとる
    #[flux_rs::spec(fn(Self, u32) -> Option<Tail>)]
    const fn tail(self, size: u32) -> Option<Tail> {
        if size == self.plain {
            Some(Tail::Absent)
        } else if size == self.ex {
            Some(Tail::At(self.plain))
        } else {
            None
        }
    }
}

/// ANSI の構造。
const NARROW: Form = Form { plain: 148, ex: 156, empty: &[0] };
/// UTF-16 の構造 (guest/wideenv.golden の version.*)。
const WIDE: Form = Form { plain: 276, ex: 284, empty: &[0, 0] };
/// 版 (major・minor・build) と VER_PLATFORM_WIN32_NT。
const VERSION: [u32; 4] = [6, 2, 9200, 2];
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

/// 構造 `info` へ OS の版を書く (GetVersionExA・GetVersionExW)。
///
/// # 契約
/// - 拒む: 読めないか書けない場所は `api` の `Unsupported`
/// - 後: 大きさが `form` の二つの一方なら版 6.2.9200 と VER_PLATFORM_WIN32_NT と空の szCSDVersion (終わりの 0 の一文字だけ) を書いて TRUE で最後のエラーを変えない。EX の大きさなら加えて [`ex_tail`] を書く (構造の後ろは書かない)。他の大きさは FALSE と ERROR_INSUFFICIENT_BUFFER @test(sake::guests version::the_default_host_matches_windows) @test(sake::guests versionex::the_default_host_matches_windows) @test(sake::guests wideenv::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書くか最後のエラーを書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, &str, Form, u32) -> Result<Reply, End>)]
fn answer_version(ctx: &mut Ctx<'_, '_, Kernel32>, api: &'static str, form: Form, info: u32) -> Result<Reply, End> {
    let size = abi::read_value::<u32>(ctx.process(), ctx.env(), Va::new(info)).or_fault()?.map_err(|_| unsupported(api, Kernel32Case::UnreadablePlace))?;
    let Some(tail) = form.tail(size) else {
        return ctx.fail(WinError::INSUFFICIENT_BUFFER, 0);
    };
    let mut bytes: Vec<u8> = crate::guest::le_bytes(&VERSION);
    // Windows 実機は szCSDVersion の終わりの 0 の一文字だけを書き、残りは変えない。
    bytes.extend_from_slice(form.empty);
    abi::write_bytes(ctx.process(), ctx.env(), Va::new(info).wrapping_add(4), &bytes).or_fault()?.map_err(|_| unsupported(api, Kernel32Case::UnwritablePlace))?;
    if let Tail::At(offset) = tail {
        abi::write_bytes(ctx.process(), ctx.env(), Va::new(info).wrapping_add(offset), &ex_tail()).or_fault()?.map_err(|_| unsupported(api, Kernel32Case::UnwritablePlace))?;
    }
    Ok(Reply::Return(TRUE))
}

/// # 契約
/// - 拒む: [`answer_version`] の拒むもの
/// - 後: ANSI の構造の [`answer_version`] @test(sake::guests version::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書くか最後のエラーを書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, (u32,)) -> Result<Reply, End>)]
fn get_version_ex_a(ctx: &mut Ctx<'_, '_, Kernel32>, (info,): (u32,)) -> Result<Reply, End> {
    answer_version(ctx, "GetVersionExA", NARROW, info)
}

/// # 契約
/// - 拒む: [`answer_version`] の拒むもの
/// - 後: UTF-16 の構造の [`answer_version`] @test(sake::guests wideenv::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書くか最後のエラーを書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, (u32,)) -> Result<Reply, End>)]
fn get_version_ex_w(ctx: &mut Ctx<'_, '_, Kernel32>, (info,): (u32,)) -> Result<Reply, End> {
    answer_version(ctx, "GetVersionExW", WIDE, info)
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
