//! shell32 が他の DLL とプロセス全体に頼むこと。shell32 の処理の関数が自分の状態 ([`super::Shell32`]) と
//! プロセスの核の外へ手を伸ばすのは、ここの関数を通すときだけ。

use sake::win::word::Word;
use sake_user32::User;
use sake::end::End;
use sake::pe::{Key, Resources};
use sake::win::encoding::Encoding;
use sake_kernel32::folders::Named;
use crate::shell32::cases::Shell32Case;
use sake::win::args::Hwnd;
use sake::win::ctx::Ctx;
use sake_shell32_core::dropfiles::calls::AcceptFiles;
use sake_shell32_core::shell::Window;
use sake_ole32::malloc;

use super::Shell32;

/// プロセスにただ一つの IMalloc (ole32 の CoGetMalloc と同じもの、guest/shmalloc.golden の get.co_same)。
///
/// # 契約
/// - 拒む: 区画を作れなければ `End` (尽きれば `Limit`)
/// - 後: ole32 の IMalloc の番地 (無ければ作る) @test(sake::guests shmalloc::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Shell32>) -> Result<u32, End>)]
pub(super) fn the_malloc(ctx: &mut Ctx<'_, '_, Shell32>) -> Result<u32, End> {
    malloc::the_malloc(&mut ctx.base())
}

/// user32 にウィンドウの WS_EX_ACCEPTFILES を合わせさせる (DragAcceptFiles)。
///
/// # 契約
/// - 拒む: [`sake_user32::caption::accept_files`] の拒むもの
/// - 後: ウィンドウの表に無いデスクトップなどは `None`。他は WM_STYLECHANGING・WM_STYLECHANGED を送る列を始める答え @test(sake::guests dragaccept::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Shell32>, AcceptFiles) -> Result<Option<sake::win::Reply>, End>)]
pub(super) fn accept_files(ctx: &mut Ctx<'_, '_, Shell32>, AcceptFiles { window, accept }: AcceptFiles) -> Result<Option<sake::win::Reply>, End> {
    sake_user32::caption::accept_files(&mut ctx.on::<User>(), window.0, accept)
}

/// 実行ファイル自身の資源の表。資源のディレクトリが無ければ `None`。
///
/// # 契約
/// - 後: 読み込んだイメージの資源の表の写し @test(sake::guests dxutwin::the_default_host_matches_windows) @test(sake::guests exticon::the_default_host_matches_windows)
pub(super) fn own_resources(ctx: &mut Ctx<'_, '_, Shell32>) -> Option<(u32, Resources)> {
    let (_, _, core, _) = ctx.layers();
    let base = core.image_base;
    match core.resources_of(base) {
        Ok(Some(resources)) => Some((base, resources.clone())),
        Ok(None) | Err(_) => None,
    }
}

/// 実行ファイル自身の資源の表のアイコンの組 `name` と、読めていれば描ける面から、共有でないアイコンを作る。
///
/// # 契約
/// - 拒む: ハンドルが尽きれば [`Shell32Case::IconHandlesExhausted`]
/// - 後: 新しいアイコンのハンドル @test(sake::guests dxutwin::the_default_host_matches_windows) @test(sake::guests iconnumbers::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — user32 がハンドルを振る途中で尽きる
pub(super) fn icon_of(ctx: &mut Ctx<'_, '_, Shell32>, group: Key, planes: Option<[Vec<u8>; 2]>) -> Result<u32, Shell32Case> {
    let (_, desk, core, _) = ctx.layers();
    sake_user32::picture::extract_resource(&mut desk.user, core.image_base, group, planes).map(|handle| handle.0).ok_or(Shell32Case::IconHandlesExhausted)
}

/// ファイルから取り出した共有でないアイコンを作る。
///
/// # 契約
/// - 拒む: ハンドルが尽きれば [`Shell32Case::IconHandlesExhausted`]
/// - 後: 新しいアイコンのハンドル @test(sake::guests iconnumbers::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — user32 がハンドルを振る途中で尽きる
pub(super) fn file_icon(ctx: &mut Ctx<'_, '_, Shell32>, planes: Option<[Vec<u8>; 2]>) -> Result<u32, Shell32Case> {
    let (_, desk, _, _) = ctx.layers();
    sake_user32::picture::extract_file(&mut desk.user, planes).map(|handle| handle.0).ok_or(Shell32Case::IconHandlesExhausted)
}

/// ANSI の名前 `name` を読み、今のディレクトリから記憶域の道筋にする。
///
/// # 契約
/// - 拒む: kernel32 の `read_path_in` の拒む名前なら `End`
/// - 後: 道筋 @test(sake::guests exticon::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 名前を読む途中で止まる (ゲストのメモリは読むだけ)
#[flux_rs::spec(fn(&mut Ctx<Shell32>, &str, u32) -> Result<Named, End>)]
pub(super) fn read_path(ctx: &mut Ctx<'_, '_, Shell32>, api: &'static str, name: u32) -> Result<Named, End> {
    sake_kernel32::folders::read_path_in(&mut ctx.base(), api, name, Encoding::Ansi)
}

/// 実行ファイルのパスの ANSI のバイト。
///
/// # 契約
/// - 後: GetModuleFileNameA(NULL) と同じパス @test(sake::guests dxutwin::the_default_host_matches_windows)
pub(super) fn exe_path<'a>(ctx: &'a Ctx<'_, '_, Shell32>) -> Option<&'a [u8]> {
    ctx.view().module_path(0)
}

/// kernel32 に、ANSI の名前 `name` のものの種類を見させる (SHPathPrepareForWriteA)。
///
/// # 契約
/// - 拒む: [`sake_kernel32::look::path_kind`] の拒むもの
/// - 後: 在れば種類、無ければそのエラー @test(sake::guests pathwrite::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 記憶域の失敗
#[flux_rs::spec(fn(&mut Ctx<Shell32>, &str, u32) -> Result<Result<sake::win::kernel32::look::Kind, sake::win::error::WinError>, End>)]
pub(super) fn path_kind(ctx: &mut Ctx<'_, '_, Shell32>, api: &'static str, name: u32) -> Result<Result<sake::win::kernel32::look::Kind, sake::win::error::WinError>, End> {
    sake_kernel32::look::path_kind(&mut ctx.base(), api, name)
}

/// user32 に、シェルのフォルダーの共有でない新しいアイコンを作らせる (ExtractIconA)。
///
/// # 契約
/// - 拒む: ハンドルが尽きれば `None`
/// - 後: 新しいアイコンのハンドル @test(sake::guests seldir::the_default_host_matches_windows)
/// - 失敗: 何も変えない @test(sake::translated guest::cursor::the_translated_run_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Shell32>) -> Option<u32>)]
pub(super) fn folder_icon(ctx: &mut Ctx<'_, '_, Shell32>) -> Option<u32> {
    sake_user32::picture::extract_folder(&mut ctx.under_mut().user).map(|icon| icon.0)
}

/// 動いているプログラムの番地の幅。
///
/// # 契約
/// - 後: x64 のプログラムなら広い語 @test(sake::guests x64shpaths::the_default_host_matches_windows)
pub(super) const fn word(ctx: &Ctx<'_, '_, Shell32>) -> Word {
    if ctx.view().is_wide() { Word::Wide } else { Word::Narrow }
}

/// kernel32 に、C: の `parts` のフォルダーを無ければ作らせる (道筋を答えたフォルダーは Windows では必ずある)。
///
/// # 契約
/// - 拒む: [`sake::win::kernel32::folders::present`] の拒むもの
/// - 後: 記憶域にフォルダーがある @test(sake::guests folderw::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 上のフォルダーだけを作って止まる
#[flux_rs::spec(fn(&mut Ctx<Shell32>, &[&str]) -> Result<(), End>)]
pub(super) fn present(ctx: &mut Ctx<'_, '_, Shell32>, parts: &[&str]) -> Result<(), End> {
    sake::win::kernel32::folders::present(ctx.env(), parts)
}

/// このスレッドが COM を初期化しているか (ole32 の状態)。
pub(super) fn com_initialized(ctx: &mut Ctx<'_, '_, Shell32>) -> bool {
    let thread = ctx.thread();
    ctx.base::<sake::win::ole32::Ole32>().dll_mut().co_init.initialized(thread)
}

/// ハンドル `hwnd` の指すもの。
pub(super) fn window(ctx: &mut Ctx<'_, '_, Shell32>, hwnd: Hwnd) -> Window {
    if hwnd.0 == sake_user32::desktop::DESKTOP {
        Window::Desktop
    } else if ctx.under_mut().user.window(hwnd.0).is_some() {
        Window::Alive
    } else {
        Window::Absent
    }
}

/// ゲストのメモリだけを借りるビュー。
pub(super) fn guest<'a>(ctx: &'a mut Ctx<'_, '_, Shell32>) -> sake_winapi::guest::Guest<'a> {
    let process = ctx.process();
    sake_winapi::guest::Guest::new(ctx.env(), process)
}
