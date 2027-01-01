//! ページの借り方。

use super::*;
use crate::win::kernel32::vm::View;

/// 利用者の範囲に `len` の読み書きできる確保を取り、`origin` として記録する。
///
/// # 契約
/// - 拒む: kome の失敗なら `End`。場所か資源が無ければ `Ok(Err(資源))` (何も記録しない)
/// - 後: 利用者の範囲の最も低い空きに読み書きできる確保を置き、記録してその先頭を返す @test(sake::guests vquery::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, PageLen, Origin) -> Result<Result<Va, Resource>, End>)]
pub fn allocate(ctx: &mut Ctx<'_, '_, Kernel32>, len: PageLen, origin: Origin) -> Result<Result<Va, Resource>, End> {
    let (win, env) = ctx.whole();
    win.allocate(env, len, origin)
}

/// [`crate::win::Windows::system_block`]: システムの範囲に `len` バイトの読み書きできる領域を取る。
///
/// # 契約
/// - 前: `len` はページの倍数 @caller
/// - 拒む: kome の失敗なら `End`。場所が無ければ `Ok(Err(資源))`
/// - 後: システムの範囲の最も低い空きに置いた領域の先頭 @test(sake::guests csreinit::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, u32) -> Result<Result<Va, Resource>, End>)]
pub fn system_block(ctx: &mut Ctx<'_, '_, Kernel32>, len: u32) -> Result<Result<Va, Resource>, End> {
    let (win, env) = ctx.whole();
    win.system_block(env, len)
}

/// 予約して先頭だけを確定する大きさ。
#[derive(Clone, Copy, Debug)]
pub struct Reserving {
    /// 予約する大きさ。
    pub len: u32,
    /// 先頭から確定する大きさ。
    pub commit: u32,
}

/// [`crate::win::Windows::reserve_committing`]: `len` バイトを予約し、先頭の `commit` バイトを確定する。
///
/// # 契約
/// - 前: `len` と `commit` はページの倍数で、`commit` は `len` 以下 @caller
/// - 拒む: kome の失敗なら `End`。場所か資源が無ければ `Ok(Err(資源))`
/// - 後: 予約して先頭を確定した確保の先頭 @test(sake::guests heapcommit::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 予約した後で止まる
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, Reserving, Origin) -> Result<Result<Va, Resource>, End>)]
pub fn reserve_committing(ctx: &mut Ctx<'_, '_, Kernel32>, asked: Reserving, origin: Origin) -> Result<Result<Va, Resource>, End> {
    let (win, env) = ctx.whole();
    win.reserve_committing(env, asked.len, asked.commit, origin)
}

/// [`crate::win::Windows::allocate`] で取った確保を外し、記録を消す。
pub fn release(ctx: &mut Ctx<'_, '_, Kernel32>, base: Va) -> Result<(), End> {
    let (win, env) = ctx.whole();
    win.release(env, base)
}

/// `VirtualFree`。
///
/// # 契約
/// - 拒む: 領域の途中からの長さ 0 の MEM_DECOMMIT、または外せなければ `End`
/// - 後: MEM_RELEASE は領域の先頭で長さ 0 なら領域を全て外す。MEM_DECOMMIT は領域の中の確定したページを予約へ戻す。違えば INVALID_PARAMETER か INVALID_ADDRESS @test(sake::headless the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 覚えを消した後や戻す途中で止まる @test(any_calls_keep_the_runtime_whole)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, Va, DataLength, Number) -> Result<Result<(), WinError>, End>)]
pub fn virtual_free(ctx: &mut Ctx<'_, '_, Kernel32>, addr: Va, size: DataLength, kind: Number) -> Result<Result<(), WinError>, End> {
    let (win, env) = ctx.whole();
    win.virtual_free(env, addr, size, kind)
}

/// `VirtualQuery`。`addr` のページから、状態と権限が同じページの並びを答える。
///
/// # 契約
/// - 拒む: Windows と形の違う確保 (ヒープなど)、イメージの書き込めるページ、sake の境界の入口や
///   システムの範囲、または並びを読めなければ `End`
/// - 後: 0x7FFF_1000 から 0xFFFE_FFFF は WOW64 の上の半分の予約 (確保の先頭 0x7FFF_0000)。利用者の範囲の外の他は INVALID_PARAMETER。確保の中なら、そのページからの状態 (確定・予約) と
///   権限が同じ並び。どの確保にも無ければ、次のマッピングまでの空き (MEM_FREE、PAGE_NOACCESS) @test(sake::guests vquery::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 調べるためにプロセス全体を借りるだけで、確保の状態は変えない
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, u32) -> Result<Result<BasicInfo, WinError>, End>)]
pub fn virtual_query(ctx: &mut Ctx<'_, '_, Kernel32>, addr: u32) -> Result<Result<BasicInfo, WinError>, End> {
    let (win, env) = ctx.whole();
    win.virtual_query(env, addr)
}

/// `VirtualAlloc`。成功すれば領域の中のアドレスを、失敗すれば `Err(エラー)` を返す。
///
/// # 契約
/// - 拒む: 扱わない種類か権限か範囲なら `End`
/// - 後: 無効な種類・権限・大きさは INVALID_PARAMETER。新しい領域なら予約して (求めれば確定して) その先頭。予約した領域の中の確定ならそのページを確定してその先頭。範囲が違えば INVALID_ADDRESS、資源が足りなければ NOT_ENOUGH_MEMORY @test(sake::headless the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 予約した後や確定を戻す途中で止まる @test(sake::gate any_calls_keep_the_runtime_whole)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, Va, DataLength, Number, Protection) -> Result<Result<u32, WinError>, End>)]
pub fn virtual_alloc(ctx: &mut Ctx<'_, '_, Kernel32>, addr: Va, size: DataLength, kind: Number, protect_value: Protection) -> Result<Result<u32, WinError>, End> {
    let (win, env) = ctx.whole();
    win.virtual_alloc(env, addr, size, kind, protect_value)
}

/// `VirtualProtect`。成功すれば、変える前の先頭のページの権限 (`PAGE_*`)。
///
/// # 契約
/// - 拒む: 扱わない権限か確保なら `End`
/// - 後: 無効な権限か大きさ 0 は INVALID_PARAMETER。範囲の全てのページが VirtualAlloc の領域の中で確定していれば権限を変えて前の権限。違えば INVALID_ADDRESS @test(sake::guests vquery::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 権限を変える途中で止まる @test(sake::guests vquery::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, Va, DataLength, Protection) -> Result<Result<u32, (WinError, u32)>, End>)]
pub fn virtual_protect(ctx: &mut Ctx<'_, '_, Kernel32>, addr: Va, size: DataLength, protect_value: Protection) -> Result<Result<u32, (WinError, u32)>, End> {
    let (win, env) = ctx.whole();
    win.virtual_protect(env, addr, size, protect_value)
}

/// 番地 `addr` のページの見え方 (触れない)。
///
/// # 契約
/// - 拒む: マッピングが 32 ビットに収まらないか、`PAGE_*` に無い権限なら `End`
/// - 後: [`crate::win::Windows::look`] の答え @test(sake::guests othermem::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 調べるためにプロセス全体を借りるだけで、確保の状態は変えない
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, u32) -> Result<Look, End>)]
pub fn look(ctx: &mut Ctx<'_, '_, Kernel32>, addr: u32) -> Result<Look, End> {
    let (win, env) = ctx.whole();
    win.look(env, addr)
}

/// `addr` から `size` バイトが全て読めるか (触れない)。
///
/// # 契約
/// - 拒む: [`look`] の拒むもの
/// - 後: [`crate::win::Windows::readable`] の答え @test(sake::guests othermem::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 調べるためにプロセス全体を借りるだけで、確保の状態は変えない
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, Va, u32) -> Result<bool, End>)]
pub fn readable(ctx: &mut Ctx<'_, '_, Kernel32>, addr: Va, size: u32) -> Result<bool, End> {
    let (win, env) = ctx.whole();
    win.readable(env, addr.get(), size)
}

/// `addr` から `size` バイトのページを留める (`hold`) か、留めるのをやめる。
///
/// # 契約
/// - 拒む: 一度に留められる数を超えるか、留めていないページをやめるなら、何も変えずに偽
/// - 後: 範囲のページは全て留めたページ (`hold`) か、全て留めたページではない @test(sake::guests othermem::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, Va, u32, bool) -> bool)]
pub fn hold_pages(ctx: &mut Ctx<'_, '_, Kernel32>, addr: Va, size: u32, hold: bool) -> bool {
    let (win, _) = ctx.whole();
    if hold { win.lock_pages(addr.get(), size) } else { win.unlock_pages(addr.get(), size) }
}

/// 利用者の範囲の確保の長さの和 (GlobalMemoryStatus の仮想の空き)。
///
/// # 契約
/// - 後: 記録した確保の長さの和 (32 ビットを超えれば u32::MAX) @test(sake::translated guest::krkrboot::the_translated_run_matches_windows)
#[must_use]
pub fn allocated_bytes(ctx: &Ctx<'_, '_, Kernel32>) -> u32 {
    ctx.view().allocated_bytes()
}

/// 呼んだスレッドのスタックの底と終わり。
///
/// # 契約
/// - 拒む: スレッドの状態が無いか、スレッド環境を読めなければ `End`
/// - 後: スタックの確保の先頭と、スレッド環境の StackBase。x64 のスレッドでは x64 のスタックのもの @test(sake::guests procthr::the_default_host_matches_windows) @test(sake::guests x64stack::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 読めない理由を覚える
#[flux_rs::spec(fn(&mut Ctx<Kernel32>) -> Result<(u32, u32), End>)]
pub fn stack_span(ctx: &mut Ctx<'_, '_, Kernel32>) -> Result<(u32, u32), End> {
    let thread = ctx.thread();
    let low = ctx.core().threads.get(&thread).ok_or(state("スレッドの状態が無い"))?.stack.get();
    let (win, env) = ctx.whole();
    if win.is_wide() {
        return win.wide_stack_span(env, thread);
    }
    let (_, high) = win.stack_limits(env, thread)?;
    Ok((low, high))
}

/// 見え方 `view` を置く ([`crate::win::Windows::map_view`])。
///
/// # 契約
/// - 拒む: [`crate::win::Windows::map_view`] の拒むもの
/// - 後: [`crate::win::Windows::map_view`] の答え @test(sake::guests filemap::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, &str, View, u32, Va) -> Result<Result<u32, WinError>, End>)]
pub fn map_view(ctx: &mut Ctx<'_, '_, Kernel32>, api: &'static str, view: View, len: u32, base: Va) -> Result<Result<u32, WinError>, End> {
    let (win, env) = ctx.whole();
    if win.own.kernel32.mappings.get(view.section).is_some_and(|shown| shown.image.is_some()) {
        return win.map_image_view(env, api, (view.section, view.offset, len), base.get());
    }
    win.map_view(env, api, view, len, base.get())
}

/// `addr` から `size` バイトを見え方として書き出せるか ([`crate::win::Windows::view_flushes`])。
///
/// # 契約
/// - 後: [`crate::win::Windows::view_flushes`] の答え @test(sake::guests flushview::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, Va, u32) -> bool)]
pub fn view_flushes(ctx: &mut Ctx<'_, '_, Kernel32>, addr: Va, size: u32) -> bool {
    ctx.whole().0.view_flushes(addr.get(), size)
}

/// `addr` を含む見え方を外す ([`crate::win::Windows::unmap_view`])。
///
/// # 契約
/// - 拒む: [`crate::win::Windows::unmap_view`] の拒むもの
/// - 後: [`crate::win::Windows::unmap_view`] の答え @test(sake::guests filemap::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, u32) -> Result<Result<(), WinError>, End>)]
pub fn unmap_view(ctx: &mut Ctx<'_, '_, Kernel32>, addr: u32) -> Result<Result<(), WinError>, End> {
    let (win, env) = ctx.whole();
    win.unmap_view(env, addr)
}
