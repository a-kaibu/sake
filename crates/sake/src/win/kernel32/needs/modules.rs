//! 読んだ DLL の表の借り方。

use sake_winapi::args::Hinstance;

use super::*;
use crate::win::step::ended;

/// 実行ファイルのファイルの名前 (パスの最後の部分)。
#[must_use]
pub fn exe_file_name<'a>(ctx: &'a Ctx<'_, '_, Kernel32>) -> &'a str {
    ctx.view().exe_file_name()
}

/// ゲストの DLL (C のランタイムか、KnownDLLs でない名前) で、中身があるか既に読み込んだか。
#[must_use]
pub fn beside_exe(ctx: &Ctx<'_, '_, Kernel32>, module: &str) -> bool {
    ctx.view().beside_exe(module)
}

/// DLL `stem` が、読み込んだ表の DLL か動作と一緒に読み込まれているか。
///
/// # 契約
/// - 後: [`sake_kernel32_core::ledger::present::Present::companion`] の答え @test(sake::guests procmods::the_default_host_matches_windows)
#[must_use]
pub fn companion(ctx: &Ctx<'_, '_, Kernel32>, stem: &str) -> bool {
    ctx.view().present().companion(stem)
}

/// 表の DLL `stem` を名前で読み込むと最後のエラーに書かれる値 (読み込んだと数える前に尋ねる)。
///
/// # 契約
/// - 拒む: [`crate::win::Windows::left_by_load`] の拒むもの
/// - 後: 書く値、変えないなら `None` @test(sake::guests loadpairs::the_default_host_matches_windows)
pub fn left_by_load(ctx: &Ctx<'_, '_, Kernel32>, api: &'static str, stem: &str) -> Result<Option<WinError>, End> {
    ctx.view().left_by_load(api, stem)
}

/// ハンドル `base` の表の DLL の名前。
///
/// # 契約
/// - 後: `base` にページを置いた表の DLL の名前、無ければ `None` @test(sake::guests dynamic::the_default_host_matches_windows)
#[must_use]
pub fn table_named(ctx: &Ctx<'_, '_, Kernel32>, base: u32) -> Option<String> {
    ctx.view().own.kernel32.ledger.named(Hinstance(base)).map(str::to_owned)
}

/// 表の DLL `stem` が、読み込まれているか、読み込まれた DLL や動作と一緒に読み込まれているか。
///
/// # 契約
/// - 後: [`crate::win::Windows::table_present`] の答え @test(sake::guests dwmods::the_default_host_matches_windows)
#[must_use]
pub fn table_present(ctx: &Ctx<'_, '_, Kernel32>, stem: &str) -> bool {
    ctx.view().table_present(stem)
}

/// 実行ファイル自身の export `symbol` のアドレス。無ければ `None`。転送なら転送先を引く。
///
/// # 契約
/// - 拒む: 転送先を引けなければ `End`
/// - 後: 実行ファイルの export のアドレス (転送なら転送先のアドレス)、無い export は `None` @test(sake::guests dynamic::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 転送先の入口を作った後で止まりうる
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, &Symbol) -> Result<Option<u32>, End>)]
pub fn find_image_export(ctx: &mut Ctx<'_, '_, Kernel32>, symbol: &Symbol) -> Result<Option<u32>, End> {
    ctx.whole().0.find_image_export(symbol)
}

/// 読み込んだ DLL `module` の export `symbol` のアドレス。無ければ `None`。転送なら転送先を引く。
///
/// # 契約
/// - 拒む: 読み込んでいない DLL、または転送先を引けなければ `End`
/// - 後: export のアドレス (転送なら転送先のアドレス)、無い export は `None` @test(sake::guests modules::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 転送先の入口を作った後で止まりうる
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, &str, &Symbol) -> Result<Option<u32>, End>)]
pub fn find_export(ctx: &mut Ctx<'_, '_, Kernel32>, module: &str, symbol: &Symbol) -> Result<Option<u32>, End> {
    ctx.whole().0.find_export(module, symbol)
}

/// kernel32 の `symbol` がゲストの中で動く関数なら、kernelbase.dll のその export のアドレス。
///
/// # 契約
/// - 拒む: ゲストの中で動く関数でなければ `Ok(None)`。kernelbase.dll の export が無ければ `End`
/// - 後: kernelbase.dll の同じ名前の export のアドレス @test(sake::guests dynamic::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — export を引けないと分かった所で止まる
#[flux_rs::sig(fn(&mut Ctx<Kernel32>, &str, &Symbol) -> Result<Option<u32>, End>)]
pub fn guest_entry(ctx: &mut Ctx<'_, '_, Kernel32>, module: &str, symbol: &Symbol) -> Result<Option<u32>, End> {
    ctx.whole().0.guest_entry(module, symbol)
}

/// x64 のプログラムが DLL `module` (".dll" を外した小文字) の `name` を呼ぶ番地。
pub fn wide_entry(ctx: &mut Ctx<'_, '_, Kernel32>, module: &str, name: &str) -> Result<u32, End> {
    ctx.whole().0.wide_entry(module, name)
}

/// 名前から引いた、ゲストの呼べる入口。
#[derive(Debug)]
pub enum Entry {
    /// 実装のある関数。
    Api(&'static crate::win::api::Api),
    /// Windows の DLL は export し、sake に無い関数 (呼ばれたら止まる)。
    Missing {
        /// DLL のファイル名。
        module: String,
        /// 名前か、`#` を付けた序数。
        symbol: String,
    },
}

/// 境界の入口 `target` のアドレス (無ければ新しい入口を作る)。入口が尽きたら `None`。
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, Entry) -> Option<u32>)]
pub fn gate_address(ctx: &mut Ctx<'_, '_, Kernel32>, entry: Entry) -> Option<u32> {
    let target = match entry {
        Entry::Api(row) => GateTarget::Api(row),
        Entry::Missing { module, symbol } => GateTarget::Missing { module, symbol },
    };
    ctx.whole().0.gate_address(target)
}

/// 呼んだスレッドがローダの錠に入る ([`crate::win::Windows::loader_enter`])。待つなら、空いてから同じ関数を初めからやり直す。
pub fn loader_enter(ctx: &mut Ctx<'_, '_, Kernel32>) -> Result<Option<Reply>, End> {
    let thread = ctx.thread();
    let (win, env) = ctx.whole();
    win.loader_enter(env, thread, crate::win::LoaderResume::Entry)
}

/// 呼んだスレッドがローダの錠から出る ([`crate::win::Windows::loader_leave`])。
pub fn loader_leave(ctx: &mut Ctx<'_, '_, Kernel32>) -> Result<(), End> {
    let thread = ctx.thread();
    let (win, env) = ctx.whole();
    win.loader_leave(env, thread)
}

/// 読んだゲストの DLL を置く ([`crate::win::Windows::place_plugs`])。
pub(in crate::win::kernel32) fn place_plugs(ctx: &mut Ctx<'_, '_, Kernel32>, root: &str, found: sake_ordered::BTreeMap<String, crate::win::modules::Plug>, altered: bool) -> Result<Vec<String>, End> {
    let (win, env) = ctx.whole();
    win.place_plugs(env, root, found, altered)
}

/// 置いたゲストの DLL を外す ([`crate::win::Windows::remove_plug`])。
pub(in crate::win::kernel32) fn remove_plug(ctx: &mut Ctx<'_, '_, Kernel32>, name: &str) -> Result<(), End> {
    let (win, env) = ctx.whole();
    win.remove_plug(env, name)
}

/// 名前のモジュールの基底。
///
/// # 契約
/// - 拒む: パスを含む名前と、一度も読み込んでいない互換層が作る DLL の名前は `Unsupported`
/// - 後: 実行ファイルのファイルの名前なら実行ファイルの基底、読み込んだ DLL ならその基底、読み込んだ表の DLL ならそのハンドル、どれでもなければ `None` @test(sake::guests modules::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, &str, &str) -> Result<Option<u32>, End>)]
pub fn module_named(ctx: &mut Ctx<'_, '_, Kernel32>, api: &'static str, name: &str) -> Result<Option<u32>, End> {
    let (win, env) = ctx.whole();
    win.module_named(env, api, name)
}

/// 見つけた基底を返すか、NULL と ERROR_MOD_NOT_FOUND で失敗する。
///
/// # 契約
/// - 拒む: 最後のエラーを書けなければ失敗
/// - 後: 見つかれば基底 (最後のエラーは変えない)、無ければ NULL と ERROR_MOD_NOT_FOUND @test(sake::guests modules::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, Option<u32>) -> Result<Reply, End>)]
pub fn module_reply(ctx: &mut Ctx<'_, '_, Kernel32>, found: Option<u32>) -> Result<Reply, End> {
    let at = ctx.at();
    let (win, env) = ctx.whole();
    win.module_reply(env, at, found)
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
