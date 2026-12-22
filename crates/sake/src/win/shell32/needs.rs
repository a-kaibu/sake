//! shell32 が他の DLL とプロセス全体に頼むこと。shell32 の処理の関数が自分の状態 ([`super::Shell32`]) と
//! プロセスの核の外へ手を伸ばすのは、ここの関数を通すときだけ (規則 ctx-needs)。

use crate::end::End;
use crate::win::ctx::Ctx;
use crate::win::ole32::malloc;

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

/// プロセスのヒープから `size` バイトのブロックを取る (SHGetSpecialFolderLocation の ITEMIDLIST。IMalloc::Free で返せる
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
    crate::win::kernel32::heap::alloc_bytes(&mut Ctx::new(win, env, at), size, false)
}

/// user32 にウィンドウ `hwnd` の WS_EX_ACCEPTFILES を `accept` にさせる (DragAcceptFiles)。
///
/// # 契約
/// - 拒む: [`crate::win::user32::caption::accept_files`] の拒むもの
/// - 後: ウィンドウが無ければ `None`。他は WM_STYLECHANGING・WM_STYLECHANGED を送る列を始める答え @test(sake::guests dragaccept::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 列を始める途中で止まる
///
/// 篩型で絞らない: ハンドルはどの値でも (user32 に渡すだけ)
#[flux_rs::spec(fn(&mut Ctx<Shell32>, u32, bool) -> Result<Option<crate::win::Reply>, End>)]
pub(super) fn accept_files(ctx: &mut Ctx<'_, '_, Shell32>, hwnd: u32, accept: bool) -> Result<Option<crate::win::Reply>, End> {
    let at = ctx.at();
    let (win, env) = ctx.whole();
    crate::win::user32::caption::accept_files(&mut Ctx::new(win, env, at), hwnd, accept)
}

/// kernel32 に、ドライブから書いた実行ファイル `file` をコマンド行 `command` (引数の無い呼び出しは `None`) で起こす読み込みを出させる (ShellExecuteExA。`elevated` は
/// 管理者に上げるか)。
///
/// # 契約
/// - 拒む: [`crate::win::kernel32::child::shell_launch`] の拒むもの
/// - 後: 無ければ `None`。有ればスレッドを止める答え (起こし終えたら SHELLEXECUTEINFOA `info` に答える) @test(sake::guests runas::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — ファイルを開いた後で止まる
///
/// 篩型で絞らない: 切れ端はどの長さでも (kernel32 に渡すだけ)
#[flux_rs::spec(fn(&mut Ctx<Shell32>, &[u8], Option<&[u8]>, crate::guest::Va, bool) -> Result<Option<crate::win::Reply>, End>)]
pub(super) fn launch(ctx: &mut Ctx<'_, '_, Shell32>, file: &[u8], command: Option<&[u8]>, info: crate::guest::Va, elevated: bool) -> Result<Option<crate::win::Reply>, End> {
    let at = ctx.at();
    let (win, env) = ctx.whole();
    crate::win::kernel32::child::shell_launch(&mut Ctx::new(win, env, at), file, command, info, elevated)
}

/// kernel32 に、ANSI の名前 `name` のものが在るかを見させる (SHGetFileInfoA)。
///
/// # 契約
/// - 拒む: [`crate::win::kernel32::folders::path_error`] の拒むもの
/// - 後: 在れば `None`、無ければそのエラー @test(sake::guests shdir::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 記憶域の失敗
///
/// 篩型で絞らない: 番地はどの値でも (kernel32 に渡すだけ)
#[flux_rs::spec(fn(&mut Ctx<Shell32>, &str, u32) -> Result<Option<crate::win::error::WinError>, End>)]
pub(super) fn path_error(ctx: &mut Ctx<'_, '_, Shell32>, api: &'static str, name: u32) -> Result<Option<crate::win::error::WinError>, End> {
    let at = ctx.at();
    let (win, env) = ctx.whole();
    crate::win::kernel32::folders::path_error(&mut Ctx::new(win, env, at), api, name)
}
