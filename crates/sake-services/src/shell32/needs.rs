//! shell32 が他の DLL とプロセス全体に頼むこと。shell32 の処理の関数が自分の状態 ([`super::Shell32`]) と
//! プロセスの核の外へ手を伸ばすのは、ここの関数を通すときだけ。

use sake_user32::User;
use sake::end::End;
use sake::pe::Key;
use crate::shell32::cases::Shell32Case;
use sake::win::ctx::Ctx;
use sake::win::ole32::malloc;

use super::Shell32;

/// プロセスにただ一つの IMalloc (ole32 の CoGetMalloc と同じもの、guest/shmalloc.golden の get.co_same)。
///
/// # 契約
/// - 拒む: 区画を作れなければ `End` (尽きれば `Limit`)
/// - 後: ole32 の IMalloc の番地 (無ければ作る) @test(sake::guests shmalloc::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 区画を作る途中で止まる
///
/// 篩型で絞らない: 整数を受け取らず、返す番地はどの値でも (載せるだけ)
#[flux_rs::spec(fn(&mut Ctx<Shell32>) -> Result<u32, End>)]
pub(super) fn the_malloc(ctx: &mut Ctx<'_, '_, Shell32>) -> Result<u32, End> {
    let at = ctx.at();
    let (win, env) = ctx.whole();
    malloc::the_malloc(&mut Ctx::new(win, env, at))
}

/// プロセスのヒープから `size` バイトのブロックを取る (SHGetSpecialFolderLocation の ITEMIDLIST と CommandLineToArgvW の答え。IMalloc::Free で返せる
/// ブロック、guest/shfolder.golden の did)。
///
/// # 契約
/// - 拒む: 取れなければ `None` (ヒープは前のまま)
/// - 後: 頼まれた大きさのブロックの先頭 @test(sake::guests shfolder::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 領域を足す途中で止まる
///
/// 篩型で絞らない: 大きさはどの値でも (ヒープに頼むだけ)
#[flux_rs::spec(fn(&mut Ctx<Shell32>, u32) -> Result<Option<u32>, End>)]
pub(super) fn heap_block(ctx: &mut Ctx<'_, '_, Shell32>, size: u32) -> Result<Option<u32>, End> {
    let at = ctx.at();
    let (win, env) = ctx.whole();
    sake::win::kernel32::heap::alloc_bytes(&mut Ctx::new(win, env, at), size, false)
}

/// 実行ファイルのパス (kernel32 の GetModuleFileNameW と同じ、UTF-16、終わりの 0 を含めない)。
///
/// # 契約
/// - 後: 実行ファイルの完全なパス @test(sake::guests cmdargv::the_default_host_matches_windows)
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: パスはどの長さでも (写すだけ)
pub(super) fn exe_path_wide(ctx: &Ctx<'_, '_, Shell32>) -> Vec<u16> {
    ctx.view().exe_path_wide()
}

/// user32 にウィンドウ `hwnd` の WS_EX_ACCEPTFILES を `accept` にさせる (DragAcceptFiles)。
///
/// # 契約
/// - 拒む: [`sake_user32::caption::accept_files`] の拒むもの
/// - 後: ウィンドウが無ければ `None`。他は WM_STYLECHANGING・WM_STYLECHANGED を送る列を始める答え @test(sake::guests dragaccept::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 列を始める途中で止まる
///
/// 篩型で絞らない: ハンドルはどの値でも (user32 に渡すだけ)
#[flux_rs::spec(fn(&mut Ctx<Shell32>, u32, bool) -> Result<Option<sake::win::Reply>, End>)]
pub(super) fn accept_files(ctx: &mut Ctx<'_, '_, Shell32>, hwnd: u32, accept: bool) -> Result<Option<sake::win::Reply>, End> {
    sake_user32::caption::accept_files(&mut ctx.on::<User>(), hwnd, accept)
}

/// 実行ファイルの最初のアイコンの組から、共有でないアイコンを作る (user32 のアイコンの表)。最初は、名前の組、番号の組の順の先頭
/// (EnumResourceNames の順)。
///
/// # 契約
/// - 拒む: 実行ファイルにアイコンの組が無ければ `Err` の [`Shell32Case::ExtractIconNone`]、ハンドルが尽きれば [`Shell32Case::IconHandlesExhausted`]
/// - 後: 新しいアイコンのハンドル @test(sake::guests dxutwin::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — user32 がハンドルを振る途中で尽きる
///
/// 篩型で絞らない: 整数を受け取らず、返すハンドルはどの値でも (user32 が振る)
#[flux_rs::spec(fn(&mut Ctx<Shell32>) -> Result<u32, Shell32Case>)]
pub(super) fn first_icon(ctx: &mut Ctx<'_, '_, Shell32>) -> Result<u32, Shell32Case> {
    const RT_GROUP_ICON: Key = Key::Id(14);
    let (_, desk, core, _) = ctx.layers();
    let module = core.image_base;
    let Ok(Some(resources)) = core.resources_of(module) else {
        return Err(Shell32Case::ExtractIconNone);
    };
    // 名前の組が番号の組より先 (資源の表の並び)。
    let mut first = None;
    for ((kind, name), _) in resources.all() {
        if *kind != RT_GROUP_ICON {
            continue;
        }
        if matches!(name, Key::Name(_)) {
            first = Some(name);
            break;
        }
        first = first.or(Some(name));
    }
    let first = first.ok_or(Shell32Case::ExtractIconNone)?.clone();
    sake_user32::picture::extract_resource(&mut desk.user, module, first).map(|handle| handle.0).ok_or(Shell32Case::IconHandlesExhausted)
}

/// 実行ファイルのパスの ANSI のバイト。
///
/// # 契約
/// - 拒む: なし
/// - 後: GetModuleFileNameA(NULL) と同じパス @test(sake::guests dxutwin::the_default_host_matches_windows)
///
/// 篩型で絞らない: 整数を受け取らず返さない
pub(super) fn exe_path<'a>(ctx: &'a Ctx<'_, '_, Shell32>) -> Option<&'a [u8]> {
    ctx.view().module_path(0)
}

/// kernel32 に、ドライブから書いた実行ファイル `file` をコマンド行 `command` (引数の無い呼び出しは `None`) で起こす読み込みを出させる (ShellExecuteExA。`elevated` は
/// 管理者に上げるか)。
///
/// # 契約
/// - 拒む: [`sake::win::kernel32::child::shell_launch`] の拒むもの
/// - 後: 無ければ `None`。有ればスレッドを止める答え (起こし終えたら SHELLEXECUTEINFOA `info` に答える) @test(sake::guests runas::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — ファイルを開いた後で止まる
///
/// 篩型で絞らない: 切れ端はどの長さでも (kernel32 に渡すだけ)
#[flux_rs::spec(fn(&mut Ctx<Shell32>, &[u8], Option<&[u8]>, sake::guest::Va, bool) -> Result<Option<sake::win::Reply>, End>)]
pub(super) fn launch(ctx: &mut Ctx<'_, '_, Shell32>, file: &[u8], command: Option<&[u8]>, info: sake::guest::Va, elevated: bool) -> Result<Option<sake::win::Reply>, End> {
    let at = ctx.at();
    let (win, env) = ctx.whole();
    sake::win::kernel32::child::shell_launch(&mut Ctx::new(win, env, at), file, command, info, elevated)
}

/// kernel32 に、ANSI の名前 `name` のものの種類を見させる (SHPathPrepareForWriteA)。
///
/// # 契約
/// - 拒む: [`sake::win::kernel32::look::path_kind`] の拒むもの
/// - 後: 在れば種類、無ければそのエラー @test(sake::guests pathwrite::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 記憶域の失敗
///
/// 篩型で絞らない: 番地はどの値でも (kernel32 に渡すだけ)
#[flux_rs::spec(fn(&mut Ctx<Shell32>, &str, u32) -> Result<Result<sake::win::kernel32::look::Kind, sake::win::error::WinError>, End>)]
pub(super) fn path_kind(ctx: &mut Ctx<'_, '_, Shell32>, api: &'static str, name: u32) -> Result<Result<sake::win::kernel32::look::Kind, sake::win::error::WinError>, End> {
    let at = ctx.at();
    let (win, env) = ctx.whole();
    sake::win::kernel32::look::path_kind(&mut Ctx::new(win, env, at), api, name)
}

/// user32 に、シェルのフォルダーの共有でない新しいアイコンを作らせる (ExtractIconA)。
///
/// # 契約
/// - 拒む: ハンドルが尽きれば `None`
/// - 後: 新しいアイコンのハンドル @test(sake::guests seldir::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 何も変えない @test(the_cursor_scenario_translated_matches_windows)
///
/// 篩型で絞らない: 整数を受け取らず、返すハンドルはどの値でも (載せるだけ)
#[flux_rs::spec(fn(&mut Ctx<Shell32>) -> Option<u32>)]
pub(super) fn folder_icon(ctx: &mut Ctx<'_, '_, Shell32>) -> Option<u32> {
    sake_user32::picture::extract_folder(&mut ctx.under_mut().user).map(|icon| icon.0)
}

/// kernel32 に、C: の `parts` のフォルダーを無ければ作らせる (道筋を答えたフォルダーは Windows では必ずある)。
///
/// # 契約
/// - 拒む: [`sake::win::kernel32::folders::present`] の拒むもの
/// - 後: 記憶域にフォルダーがある @test(sake::guests folderw::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 上のフォルダーだけを作って止まる
///
/// 篩型で絞らない: 部分の数はいくつでも (kernel32 に渡すだけ)
#[flux_rs::spec(fn(&mut Ctx<Shell32>, &[&str]) -> Result<(), End>)]
pub(super) fn present(ctx: &mut Ctx<'_, '_, Shell32>, parts: &[&str]) -> Result<(), End> {
    sake::win::kernel32::folders::present(ctx.env(), parts)
}

/// kernel32 に、ゲストの名前 `name` の単位を読ませる (SHCreateDirectory の類)。
///
/// # 契約
/// - 拒む: [`sake::win::kernel32::folders::tree::read_units`] の拒むもの
/// - 後: 名前の単位 (読めなければ `Err` の答え) @test(sake::guests shmkdir::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — kome の失敗
///
/// 篩型で絞らない: 番地はどの値でも (kernel32 に渡すだけ)
#[flux_rs::spec(fn(&mut Ctx<Shell32>, &str, u32, sake::win::kernel32::folders::Chars) -> Result<Result<Vec<u16>, sake::win::Reply>, End>)]
pub(super) fn read_units(ctx: &mut Ctx<'_, '_, Shell32>, api: &'static str, name: u32, chars: sake::win::kernel32::folders::Chars) -> Result<Result<Vec<u16>, sake::win::Reply>, End> {
    let at = ctx.at();
    let (win, env) = ctx.whole();
    sake::win::kernel32::folders::tree::read_units(&mut Ctx::new(win, env, at), api, name, chars)
}

/// kernel32 に、ディレクトリを作る関数のセキュリティ属性を確かめさせる。
///
/// # 契約
/// - 拒む: [`sake::win::kernel32::folders::tree::check_security`] の拒むもの
/// - 後: NULL か記述子の無い属性なら `Ok(())` @test(sake::guests shmkdir::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 記述子の欄を読む途中で止まる
///
/// 篩型で絞らない: 番地はどの値でも (kernel32 に渡すだけ)
#[flux_rs::spec(fn(&mut Ctx<Shell32>, &str, u32) -> Result<(), End>)]
pub(super) fn check_security(ctx: &mut Ctx<'_, '_, Shell32>, api: &'static str, security: u32) -> Result<(), End> {
    let at = ctx.at();
    let (win, env) = ctx.whole();
    sake::win::kernel32::folders::tree::check_security(&mut Ctx::new(win, env, at), api, security)
}

/// kernel32 に、単位の名前 `units` のディレクトリを一つ作らせる。
///
/// # 契約
/// - 拒む: [`sake::win::kernel32::folders::tree::create_directory_units`] の拒むもの
/// - 後: 作れたかのエラー @test(sake::guests shmkdir::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 変化の通知の途中で止まる
///
/// 篩型で絞らない: 単位はどの値でも (kernel32 に渡すだけ)
#[flux_rs::spec(fn(&mut Ctx<Shell32>, &str, &[u16]) -> Result<sake::win::error::WinError, End>)]
pub(super) fn create_directory(ctx: &mut Ctx<'_, '_, Shell32>, api: &'static str, units: &[u16]) -> Result<sake::win::error::WinError, End> {
    let at = ctx.at();
    let (win, env) = ctx.whole();
    sake::win::kernel32::folders::tree::create_directory_units(&mut Ctx::new(win, env, at), api, units)
}

/// kernel32 の仕事を、このスレッドの呼び出しとして行う。
///
/// # 契約
/// - 後: `work` の答え
/// - 変える: ctx
/// - 失敗: 変えうる ctx — `work` の失敗
///
/// 篩型で絞らない: 整数を受け取らず返さない
pub(super) fn on_kernel32<T>(ctx: &mut Ctx<'_, '_, Shell32>, work: impl FnOnce(&mut Ctx<'_, '_, sake::win::kernel32::Kernel32>) -> T) -> T {
    let at = ctx.at();
    let (win, env) = ctx.whole();
    work(&mut Ctx::new(win, env, at))
}
