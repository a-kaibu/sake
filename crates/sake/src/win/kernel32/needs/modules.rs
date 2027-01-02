//! 読んだ DLL の表の借り方。

use sake_winapi::args::Hinstance;
use sake_winload::loading::Placing;

use super::*;
use crate::win::step::ended;

/// 実行ファイルのファイルの名前 (パスの最後の部分)。
#[must_use]
pub fn exe_file_name<'a>(ctx: &'a Ctx<'_, '_, Kernel32>) -> &'a str {
    ctx.view().exe_file_name()
}

/// 呼んだスレッドがローダの錠に入る ([`crate::win::Windows::loader_enter`])。待つなら、空いてから同じ関数を初めからやり直す。
pub fn loader_enter(ctx: &mut Ctx<'_, '_, Kernel32>) -> Result<Option<Reply>, End> {
    let thread = ctx.thread();
    let (win, env) = ctx.whole();
    win.loader_enter(env, thread, crate::win::LoaderResume::Entry)
}

/// 読んだゲストの DLL を置く ([`crate::win::Windows::place_plugs`])。
pub fn place_plugs(ctx: &mut Ctx<'_, '_, Kernel32>, Placing { root, found, altered }: Placing) -> Result<Vec<String>, End> {
    let (win, env) = ctx.whole();
    win.place_plugs(env, &root, found, altered)
}

/// 置いたゲストの DLL を外す ([`crate::win::Windows::remove_plug`])。
pub fn remove_plug(ctx: &mut Ctx<'_, '_, Kernel32>, name: &str) -> Result<(), End> {
    let (win, env) = ctx.whole();
    win.remove_plug(env, name)
}

/// 基底が `module` のモジュール (0 は実行ファイル) のパス。
#[must_use]
pub fn module_path<'a>(ctx: &'a Ctx<'_, '_, Kernel32>, module: u32) -> Option<&'a [u8]> {
    ctx.view().module_path(module)
}

/// プロセスに読み込まれているモジュールの基底の一覧 ([`Windows::module_bases`])。
pub fn module_bases(ctx: &mut Ctx<'_, '_, Kernel32>, api: &'static str) -> Result<Vec<u32>, End> {
    let (win, env) = ctx.whole();
    win.module_bases(env).map_err(|halt| ended(api, halt))
}

/// 基底 `base` のモジュールのパスと参照の数 ([`Windows::module_entry`])。
#[must_use]
pub fn module_entry<'a>(ctx: &'a Ctx<'_, '_, Kernel32>, base: u32) -> Option<(&'a [u8], u32)> {
    ctx.view().module_entry(base)
}

/// ハンドル `module` の読み込んだ表の DLL の、Windows が覚えているパス ([`sake_kernel32_core::ledger::present::Present::path`])。
#[must_use]
pub fn table_path<'a>(ctx: &'a Ctx<'_, '_, Kernel32>, module: u32) -> TablePath<'a> {
    ctx.view().present().path(Hinstance(module))
}
