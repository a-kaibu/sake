//! A 版のファイルの関数の名前のコードページ (kernel32 の `SetFileApisToOEM`・`SetFileApisToANSI`・`AreFileApisANSI`)。
//!
//! `SetFileApisToOEM` の後は、受け取る名前だけを OEM のコードページで読む。返す名前 (`FindFirstFileA`・`GetCurrentDirectoryA`・
//! `GetFullPathNameA`・`GetModuleFileNameA`・`GetTempFileNameA`) は ANSI のまま (Windows 実機 guest/oemnames.golden と guest/oemmore.golden)。
//! 受け取る側が [`NamePage`]、返す側が [`CodePage`] を取るので、取り違えはコンパイルの誤りになる。
//! 環境変数の値・コマンド行・shell32 と winmm の名前は、いつも ANSI。

use sake::end::End;
use sake::win::Reply;
use sake::win::api::{Api, TRUE, api};
use sake::win::ctx::Ctx;
use sake::win::kernel32::Kernel32;
use sake::win::kernel32::names::{NameKind, NamePage};

/// 名前のコードページの関数。
pub static APIS: [Api; 3] = [
    api!(Kernel32, "AreFileApisANSI", portable are_file_apis_ansi),
    api!(Kernel32, "SetFileApisToANSI", set_file_apis_to_ansi),
    api!(Kernel32, "SetFileApisToOEM", portable set_file_apis_to_oem),
];

/// 呼んだプロセスの、受け取る名前のコードページ。
///
/// # 契約
/// - 後: 実行の設定の地域と、最後に呼ばれた `SetFileApisToOEM`・`SetFileApisToANSI` の選んだ種類 @test(sake::guests oemnames::the_default_host_matches_windows) @test(sake::guests oemmore::the_default_host_matches_windows)
#[must_use]
pub fn name_page(ctx: &Ctx<'_, '_, Kernel32>) -> NamePage {
    NamePage { region: ctx.core().code_page, kind: ctx.dll().name_kind }
}

/// # 契約
/// - 拒む: なし
/// - 後: ANSI で読むなら TRUE、OEM で読むなら FALSE。最後のエラーは変えない (guest/sysmisc.golden の fileapis.ansi) @test(sake::guests sysmisc::the_default_host_matches_windows) @test(sake::guests oemnames::the_default_host_matches_windows)
/// - 変える: なし
/// - 失敗: 何も変えない
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, ()) -> Result<Reply, End>)]
fn are_file_apis_ansi(ctx: &mut Ctx<'_, '_, Kernel32>, (): ()) -> Result<Reply, End> {
    Ok(Reply::Return(ctx.dll().name_kind.answer()))
}

/// # 契約
/// - 拒む: なし
/// - 後: 受け取る名前を ANSI で読む。最後のエラーは変えない @test(sake::guests oemnames::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 何も変えない
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, ()) -> Result<Reply, End>)]
fn set_file_apis_to_ansi(ctx: &mut Ctx<'_, '_, Kernel32>, (): ()) -> Result<Reply, End> {
    ctx.dll_mut().name_kind = NameKind::Ansi;
    Ok(Reply::Return(TRUE))
}

/// # 契約
/// - 拒む: なし
/// - 後: 受け取る名前を OEM で読む。最後のエラーは変えない @test(sake::guests oemnames::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 何も変えない
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, ()) -> Result<Reply, End>)]
fn set_file_apis_to_oem(ctx: &mut Ctx<'_, '_, Kernel32>, (): ()) -> Result<Reply, End> {
    ctx.dll_mut().name_kind = NameKind::Oem;
    Ok(Reply::Return(TRUE))
}
