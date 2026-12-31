//! ole32 が他の DLL とプロセス全体に頼むこと。ole32 の処理の関数が自分の状態 ([`super::Ole32`]) と
//! プロセスの核の外へ手を伸ばすのは、ここの関数を通すときだけ。

use sake::end::End;
use sake::win::args::Hglobal;
use sake::win::ctx::Ctx;
use sake::win::step::Guest;
use sake_ole32_core::hstream::calls::HStreams;
use sake_kernel32::global;

use sake::win::ole32::Ole32;

/// oleaut32 がプロセスに読み込まれているか。
///
/// # 契約
/// - 後: 表の DLL として読み込まれているか、他の DLL や動作と一緒に読み込まれていれば真 @test(sake::guests wicloaded::the_default_host_matches_windows) @test(sake::guests comlast::the_default_host_matches_windows)
pub(crate) fn automation_present(ctx: &Ctx<'_, '_, Ole32>) -> bool {
    ctx.view().table_present("oleaut32")
}

/// 流れのブロック `handle` の今の中身 (kernel32 のブロックの表)。
///
/// # 契約
/// - 拒む: Global のブロックでない手なら `End`
/// - 後: 中身の場所・大きさ・鍵を外すと最後のエラーが 0 になるか @test(sake::guests olestream::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — kernel32 の文脈を借りるだけで、ブロックの表は変えない
#[flux_rs::spec(fn(&mut Ctx<Ole32>, &str, u32) -> Result<global::Contents, End>)]
pub(crate) fn contents(ctx: &mut Ctx<'_, '_, Ole32>, api: &'static str, handle: u32) -> Result<global::Contents, End> {
    global::contents(&mut ctx.base(), api, handle)
}

/// 流れのための空の動かせるブロック。
///
/// # 契約
/// - 拒む: ブロックを取れなければ `End`
/// - 後: 大きさ 0 のブロックの手 @test(sake::guests olestream::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Ole32>, &str) -> Result<u32, End>)]
pub(crate) fn empty_block(ctx: &mut Ctx<'_, '_, Ole32>, api: &'static str) -> Result<u32, End> {
    global::alloc_empty(&mut ctx.base(), api)
}

/// 流れのブロック `handle` を `bytes` バイトにする。
///
/// # 契約
/// - 拒む: Global のブロックでない手か、伸縮できなければ `End`
/// - 後: 伸縮した後の手。伸びた所は 0 @test(sake::guests olestream::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Ole32>, &str, u32, u32) -> Result<u32, End>)]
pub(crate) fn resize_block(ctx: &mut Ctx<'_, '_, Ole32>, api: &'static str, handle: u32, bytes: u32) -> Result<u32, End> {
    global::resize(&mut ctx.base(), api, Hglobal(handle), bytes)
}

/// 流れのブロック `handle` を解放する。
///
/// # 契約
/// - 拒む: Global のブロックでない手なら `End`
/// - 後: ブロックを解放した @test(sake::guests olepicture::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — kernel32 の文脈を借りるだけで、解放する前の状態のまま
#[flux_rs::spec(fn(&mut Ctx<Ole32>, &str, u32) -> Result<(), End>)]
pub(crate) fn free_block(ctx: &mut Ctx<'_, '_, Ole32>, api: &'static str, handle: u32) -> Result<(), End> {
    global::free_block(&mut ctx.base(), api, handle)
}

/// WebBrowser の部品を作る関数 (guest/crt/sakeweb.c の `CreateWebBrowser(iid, out)`) の番地。プロセスで最初なら DLL を読み込む。
///
/// # 契約
/// - 拒む: DLL を置けなければ `End`
/// - 後: 読み込んだ DLL の関数の番地 @test(sake::guests webhost::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Ole32>) -> Result<u32, End>)]
pub(crate) fn web_browser_maker(ctx: &mut Ctx<'_, '_, Ole32>) -> Result<u32, End> {
    let (win, env) = ctx.whole();
    win.web_browser_maker(env)
}

/// ゲストの中で動く quartz.dll の export `name` の番地。読み込んでいなければ先に置く。
///
/// # 契約
/// - 拒む: quartz.dll を置けないか、export が無ければ `End`
/// - 後: quartz.dll は読み込んである @test(sake::guests comgraph::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Ole32>, &str) -> Result<u32, End>)]
pub(crate) fn quartz_export(ctx: &mut Ctx<'_, '_, Ole32>, name: &str) -> Result<u32, End> {
    let (win, env) = ctx.whole();
    win.runtime_export(env, "quartz.dll", name)
}

/// 呼んだプロセスのメモリ。
pub(crate) fn guest<'a>(ctx: &'a mut Ctx<'_, '_, Ole32>) -> Guest<'a> {
    let process = ctx.process();
    Guest::new(ctx.env(), process)
}

/// HGLOBAL の上の流れの関数が借りるもの。
pub(crate) fn streams<'a>(ctx: &'a mut Ctx<'_, '_, Ole32>) -> HStreams<'a> {
    let process = ctx.process();
    let (ole32, _, env) = ctx.parts();
    HStreams { guest: Guest::new(env, process), streams: &mut ole32.streams }
}

/// 状態を借りない関数のビュー。
pub(crate) const fn unit(_: &mut Ctx<'_, '_, Ole32>) {}
