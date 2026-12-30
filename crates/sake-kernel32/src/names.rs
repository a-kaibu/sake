//! A 版のファイルの関数の名前のコードページ (kernel32 の `SetFileApisToOEM`・`SetFileApisToANSI`・`AreFileApisANSI`)。
//!
//! `SetFileApisToOEM` の後は、受け取る名前だけを OEM のコードページで読む。返す名前 (`FindFirstFileA`・`GetCurrentDirectoryA`・
//! `GetFullPathNameA`・`GetModuleFileNameA`・`GetTempFileNameA`) は ANSI のまま (Windows 実機 guest/oemnames.golden と guest/oemmore.golden)。
//! 受け取る側が [`NamePage`]、返す側が [`CodePage`] を取るので、取り違えはコンパイルの誤りになる。
//! 環境変数の値・コマンド行・shell32 と winmm の名前は、いつも ANSI。
//!
//! 処理は [`sake_kernel32_core::files::file_apis`] にある。

use sake::win::api::{Api, api};
use sake::win::ctx::Ctx;
use sake::win::kernel32::Kernel32;
use sake::win::kernel32::names::{NameKind, NamePage};
use sake_kernel32_core::files::file_apis::{are_file_apis_ansi, set_file_apis_to_ansi, set_file_apis_to_oem};

/// 名前のコードページの関数。
pub static APIS: [Api; 3] = [
    api!(Kernel32, "AreFileApisANSI", pure(name_kind) are_file_apis_ansi),
    api!(Kernel32, "SetFileApisToANSI", narrow pure(name_kind) set_file_apis_to_ansi),
    api!(Kernel32, "SetFileApisToOEM", pure(name_kind) set_file_apis_to_oem),
];

/// 呼んだプロセスの、受け取る名前のコードページの種類。
fn name_kind<'a>(ctx: &'a mut Ctx<'_, '_, Kernel32>) -> &'a mut NameKind {
    &mut ctx.dll_mut().name_kind
}

/// 呼んだプロセスの、受け取る名前のコードページ。
///
/// # 契約
/// - 後: 実行の設定の地域と、最後に呼ばれた `SetFileApisToOEM`・`SetFileApisToANSI` の選んだ種類 @test(sake::guests oemnames::the_default_host_matches_windows) @test(sake::guests oemmore::the_default_host_matches_windows)
#[must_use]
pub fn name_page(ctx: &Ctx<'_, '_, Kernel32>) -> NamePage {
    NamePage { region: ctx.core().code_page, kind: ctx.dll().name_kind }
}
