//! ole32 が他の DLL とプロセス全体に頼むこと。ole32 の処理の関数が自分の状態 ([`super::Ole32`]) と
//! プロセスの核の外へ手を伸ばすのは、ここの関数を通すときだけ (規則 ctx-needs)。

use crate::end::End;
use crate::win::Reply;
use crate::win::ctx::Ctx;
use crate::win::dsound::{Version, api as dsound};
use crate::win::kernel32::{global, heap};
use crate::win::oleaut32::{bstr, errinfo};
use crate::win::winmm::wasapi;
use crate::win::windowscodecs::{factory, loads};

use super::Ole32;

/// 呼んだスレッドの COM の状態を作ったと、エラーの情報の側に伝える (初めての SetErrorInfo が最後のエラーを変えなくなる)。
///
/// # 契約
/// - 後: 呼んだスレッドのエラーの情報の欄がある @test(sake::guests errtouch::the_default_host_matches_windows)
/// - 変える: ctx
///
/// 篩型で絞らない: 整数を受け取らず返さない
#[flux_rs::spec(fn(&mut Ctx<Ole32>))]
pub(super) fn touch_error_info(ctx: &mut Ctx<'_, '_, Ole32>) {
    let thread = ctx.thread();
    let (win, _) = ctx.whole();
    win.oleaut32.errors.touch(thread);
}

/// 呼んだスレッドのエラーの情報を手放し、Release を呼んでから 0 を返す答え (最後の CoUninitialize)。
///
/// # 契約
/// - 拒む: 関数の表を読めなければ access violation の答え、kome の失敗なら `End`
/// - 後: 情報が無ければすぐに 0 @test(sake::guests errgive::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 情報を手放した後で止まる
///
/// 篩型で絞らない: 整数を受け取らない
#[flux_rs::spec(fn(&mut Ctx<Ole32>) -> Result<Reply, End>)]
pub(super) fn abandon_error_info(ctx: &mut Ctx<'_, '_, Ole32>) -> Result<Reply, End> {
    let at = ctx.at();
    let thread = ctx.thread();
    let (win, env) = ctx.whole();
    match win.oleaut32.errors.abandon(thread) {
        Some(object) => errinfo::release(&mut Ctx::new(win, env, at), object, 0),
        None => Ok(Reply::Return(0)),
    }
}

/// oleaut32 がプロセスに読み込まれているか。
///
/// # 契約
/// - 後: 表の DLL として読み込まれているか、他の DLL や動作と一緒に読み込まれていれば真 @test(sake::guests wicloaded::the_default_host_matches_windows) @test(sake::guests comlast::the_default_host_matches_windows)
pub(super) fn automation_present(ctx: &Ctx<'_, '_, Ole32>) -> bool {
    ctx.view().table_present("oleaut32")
}

/// プロセスの最後の CoUninitialize が、クラスで載せた windowscodecs を降ろす。
///
/// # 契約
/// - 後: [`loads::apartments_ended`] に従う @test(sake::guests wicthread::the_default_host_matches_windows)
/// - 変える: ctx
pub(super) fn apartments_ended(ctx: &mut Ctx<'_, '_, Ole32>) {
    loads::apartments_ended(ctx.whole().0);
}

/// 流れのブロック `handle` の今の中身 (kernel32 のブロックの表)。
///
/// # 契約
/// - 拒む: Global のブロックでない手なら `End`
/// - 後: 中身の場所・大きさ・鍵を外すと最後のエラーが 0 になるか @test(sake::guests olestream::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — kernel32 の文脈を借りるだけで、ブロックの表は変えない
///
/// 篩型で絞らない: 番地や語はどの値でも (ゲストのメモリを読み書きするだけ)
#[flux_rs::spec(fn(&mut Ctx<Ole32>, &str, u32) -> Result<global::Contents, End>)]
pub(super) fn contents(ctx: &mut Ctx<'_, '_, Ole32>, api: &'static str, handle: u32) -> Result<global::Contents, End> {
    let at = ctx.at();
    let (win, env) = ctx.whole();
    global::contents(&Ctx::new(win, env, at), api, handle)
}

/// 流れのための空の動かせるブロック。
///
/// # 契約
/// - 拒む: ブロックを取れなければ `End`
/// - 後: 大きさ 0 のブロックの手 @test(sake::guests olestream::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — ヒープを足す途中で止まる
///
/// 篩型で絞らない: 整数を受け取らず、返す手はどの値でも (載せるだけ)
#[flux_rs::spec(fn(&mut Ctx<Ole32>, &str) -> Result<u32, End>)]
pub(super) fn empty_block(ctx: &mut Ctx<'_, '_, Ole32>, api: &'static str) -> Result<u32, End> {
    let at = ctx.at();
    let (win, env) = ctx.whole();
    global::alloc_empty(&mut Ctx::new(win, env, at), api)
}

/// 流れのブロック `handle` を `bytes` バイトにする。
///
/// # 契約
/// - 拒む: Global のブロックでない手か、伸縮できなければ `End`
/// - 後: 伸縮した後の手。伸びた所は 0 @test(sake::guests olestream::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 中身を写す途中で止まる
///
/// 篩型で絞らない: 番地や語はどの値でも (ゲストのメモリを読み書きするだけ)
#[flux_rs::spec(fn(&mut Ctx<Ole32>, &str, u32, u32) -> Result<u32, End>)]
pub(super) fn resize_block(ctx: &mut Ctx<'_, '_, Ole32>, api: &'static str, handle: u32, bytes: u32) -> Result<u32, End> {
    let at = ctx.at();
    let (win, env) = ctx.whole();
    global::resize(&mut Ctx::new(win, env, at), api, handle, bytes)
}

/// 流れのブロック `handle` を解放する。
///
/// # 契約
/// - 拒む: Global のブロックでない手なら `End`
/// - 後: ブロックを解放した @test(sake::guests olepicture::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — kernel32 の文脈を借りるだけで、解放する前の状態のまま
///
/// 篩型で絞らない: 番地や語はどの値でも (ゲストのメモリを読み書きするだけ)
#[flux_rs::spec(fn(&mut Ctx<Ole32>, &str, u32) -> Result<(), End>)]
pub(super) fn free_block(ctx: &mut Ctx<'_, '_, Ole32>, api: &'static str, handle: u32) -> Result<(), End> {
    let at = ctx.at();
    let (win, env) = ctx.whole();
    global::free_block(&mut Ctx::new(win, env, at), api, handle)
}

/// プロセスのヒープから `size` バイトのブロックを取る (IMalloc::Alloc)。
///
/// # 契約
/// - 拒む: 取れなければ `None` (ヒープは前のまま)
/// - 後: 8 バイトの境の、頼まれた大きさのブロックの先頭 @test(sake::guests shmalloc::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 領域を足す途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Ole32>, u32) -> Result<Option<u32>, End>)]
pub(super) fn heap_alloc(ctx: &mut Ctx<'_, '_, Ole32>, size: u32) -> Result<Option<u32>, End> {
    let at = ctx.at();
    let (win, env) = ctx.whole();
    heap::alloc_bytes(&mut Ctx::new(win, env, at), size, false)
}

/// プロセスのヒープの使っているブロック `start` の頼まれた大きさ (IMalloc::GetSize・DidAlloc)。
///
/// # 契約
/// - 拒む: 使っているブロックの先頭でなければ `None`
/// - 後: ブロックに最後に頼まれた大きさ @test(sake::guests shmalloc::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Ole32>, u32) -> Option<u32>)]
pub(super) fn heap_size(ctx: &mut Ctx<'_, '_, Ole32>, start: u32) -> Option<u32> {
    let at = ctx.at();
    let (win, env) = ctx.whole();
    heap::size_of(&Ctx::new(win, env, at), start)
}

/// プロセスのヒープの使っているブロック `start` を `size` バイトへ伸縮する (IMalloc::Realloc)。
///
/// # 契約
/// - 前: `start` はプロセスのヒープの使っているブロックの先頭 @caller
/// - 拒む: 確保できなければ `None` (前のブロックは残る)
/// - 後: 伸縮したブロックの先頭 (動けば前の中身を写す) @test(sake::guests shmalloc::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 新しいブロックを取った後で写す途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Ole32>, u32, u32) -> Result<Option<u32>, End>)]
pub(super) fn heap_resize(ctx: &mut Ctx<'_, '_, Ole32>, start: u32, size: u32) -> Result<Option<u32>, End> {
    let at = ctx.at();
    let (win, env) = ctx.whole();
    heap::resize_bytes(&mut Ctx::new(win, env, at), start, size, false, true)
}

/// プロセスのヒープの使っているブロック `start` を解放する (IMalloc::Free)。
///
/// # 契約
/// - 拒む: 使っているブロックの先頭でなければ `false` で何も変えない
/// - 後: ブロックを解放して `true` @test(sake::guests shmalloc::the_default_host_matches_windows)
/// - 変える: ctx
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Ole32>, u32) -> bool)]
pub(super) fn heap_free(ctx: &mut Ctx<'_, '_, Ole32>, start: u32) -> bool {
    let at = ctx.at();
    let (win, env) = ctx.whole();
    heap::free_bytes(&mut Ctx::new(win, env, at), start)
}

/// 作ったまま (Initialize の前) の DirectSound の装置を作り、`iid` のポインタを引く (CoCreateInstance の作り手)。
///
/// # 契約
/// - 拒む: 装置が答えない IID なら `None` (装置は残らない)。COM の区画を作れなければ `End`
/// - 後: `eight` なら版 8 の、他は版 7 の装置の `iid` のポインタ @test(sake::guests comdsound::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 区画を作る途中で止まる
///
/// 篩型で絞らない: IID と真偽はどの値でも (比べるだけ)
#[flux_rs::spec(fn(&mut Ctx<Ole32>, bool, [u8; 16]) -> Result<Option<u32>, End>)]
pub(super) fn make_sound_device(ctx: &mut Ctx<'_, '_, Ole32>, eight: bool, iid: [u8; 16]) -> Result<Option<u32>, End> {
    let at = ctx.at();
    let (win, env) = ctx.whole();
    let version = if eight { Version::Eight } else { Version::Seven };
    dsound::activate(&mut Ctx::new(win, env, at), version, iid)
}

/// WebBrowser の部品を作る関数 (guest/crt/sakeweb.c の `CreateWebBrowser(iid, out)`) の番地。プロセスで最初なら DLL を読み込む。
///
/// # 契約
/// - 拒む: DLL を置けなければ `End`
/// - 後: 読み込んだ DLL の関数の番地 @test(sake::guests webhost::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 置く途中で止まる
///
/// 篩型で絞らない: 返す番地はどの値でも (結ぶだけ)
#[flux_rs::spec(fn(&mut Ctx<Ole32>) -> Result<u32, End>)]
pub(super) fn web_browser_maker(ctx: &mut Ctx<'_, '_, Ole32>) -> Result<u32, End> {
    let (win, env) = ctx.whole();
    win.web_browser_maker(env)
}

/// `text` の新しい BSTR (oleaut32 の SysAllocStringLen と同じ置き方)。
///
/// # 契約
/// - 拒む: ヒープから取れなければ `api` の `End`
/// - 後: `text` を UTF-16 で持つ BSTR の番地 @test(sake::guests wmi::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — ブロックを取った後で書く途中で止まる
///
/// 篩型で絞らない: 番地と文字列はどの値でも (ゲストのメモリへ書くだけ)
#[flux_rs::spec(fn(&mut Ctx<Ole32>, &str, &str) -> Result<u32, End>)]
pub(super) fn string(ctx: &mut Ctx<'_, '_, Ole32>, api: &'static str, text: &str) -> Result<u32, End> {
    let at = ctx.at();
    let (win, env) = ctx.whole();
    bstr::string(&mut Ctx::new(win, env, at), api, &crate::text::Wide::new(text.encode_utf16().collect()))
}

/// 音の終端を列挙する物の `iid` のポインタを引く (CoCreateInstance の作り手)。
///
/// # 契約
/// - 拒む: 測っていない IID か、COM の区画を作れなければ `api` の `End`
/// - 後: 答えない IID なら `None`、他はプロセスに一つの物のポインタ @test(sake::guests wasapidev::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 区画を作る途中で止まる
///
/// 篩型で絞らない: IID はどの値でも (比べるだけ)
#[flux_rs::spec(fn(&mut Ctx<Ole32>, &str, [u8; 16]) -> Result<Option<u32>, End>)]
pub(super) fn find_sound_endpoints(ctx: &mut Ctx<'_, '_, Ole32>, api: &'static str, iid: [u8; 16]) -> Result<Option<u32>, End> {
    let at = ctx.at();
    let (win, env) = ctx.whole();
    wasapi::activate(&mut Ctx::new(win, env, at), api, iid)
}

/// ゲストの中で動く quartz.dll の export `name` の番地。読み込んでいなければ先に置く。
///
/// # 契約
/// - 拒む: quartz.dll を置けないか、export が無ければ `End`
/// - 後: quartz.dll は読み込んである @test(sake::guests comgraph::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 置く途中で止まる
///
/// 篩型で絞らない: 返す番地はどの値でも (探すだけ)
#[flux_rs::spec(fn(&mut Ctx<Ole32>, &str) -> Result<u32, End>)]
pub(super) fn quartz_export(ctx: &mut Ctx<'_, '_, Ole32>, name: &str) -> Result<u32, End> {
    let (win, env) = ctx.whole();
    win.runtime_export(env, "quartz.dll", name)
}

/// WIC の工場を作り、`iid` のポインタを引く (CoCreateInstance の作り手)。
///
/// # 契約
/// - 拒む: 工場が答えない IID なら `None` (物は残らない)。測っていない IID と、作れない COM の区画なら `End`
/// - 後: 参照 1 の新しい工場の `iid` のポインタ @test(sake::guests wicfactory::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 区画を作る途中で止まる
///
/// 篩型で絞らない: IID はどの値でも (比べるだけ)
#[flux_rs::spec(fn(&mut Ctx<Ole32>, &str, [u8; 16]) -> Result<Option<u32>, End>)]
pub(super) fn make_imaging_factory(ctx: &mut Ctx<'_, '_, Ole32>, api: &'static str, iid: [u8; 16]) -> Result<Option<u32>, End> {
    let at = ctx.at();
    let (win, env) = ctx.whole();
    factory::activate(&mut Ctx::new(win, env, at), api, iid)
}
