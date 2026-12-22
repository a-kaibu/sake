//! windowscodecs が他の DLL に頼むこと。windowscodecs の処理の関数が自分の状態 ([`super::Windowscodecs`]) と
//! プロセスの核の外へ手を伸ばすのは、ここの関数を通すときだけ (規則 ctx-needs)。

use crate::end::End;
use crate::win::ctx::Ctx;
use crate::win::kernel32::heap;

use super::Windowscodecs;

/// プロセスのヒープから、0 で埋めた `size` バイトのブロックを取る (画素の置き場)。
///
/// # 契約
/// - 拒む: 取れなければ `None` (ヒープは前のまま)
/// - 後: 8 バイトの境の、頼まれた大きさの 0 のブロックの先頭 @test(sake::guests wicbitmap::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 領域を足す途中で止まる
///
/// 篩型で絞らない: 大きさはどの値でも (取れなければ拒む)
#[flux_rs::spec(fn(&mut Ctx<Windowscodecs>, u32) -> Result<Option<u32>, End>)]
pub(super) fn block(ctx: &mut Ctx<'_, '_, Windowscodecs>, size: u32) -> Result<Option<u32>, End> {
    let at = ctx.at();
    let (win, env) = ctx.whole();
    heap::alloc_bytes(&mut Ctx::new(win, env, at), size, true)
}

/// [`block`] で取ったブロックを返す。
///
/// # 契約
/// - 前: `start` は [`block`] で取って返していないブロック @caller
/// - 拒む: 使っているブロックの先頭でなければ `false` で何も変えない
/// - 後: ブロックを返して `true` @test(sake::guests wicbitmap::the_default_host_matches_windows)
/// - 変える: ctx
///
/// 篩型で絞らない: 番地はどの値でも (拒む)
#[flux_rs::spec(fn(&mut Ctx<Windowscodecs>, u32) -> bool)]
pub(super) fn free_block(ctx: &mut Ctx<'_, '_, Windowscodecs>, start: u32) -> bool {
    let at = ctx.at();
    let (win, env) = ctx.whole();
    heap::free_bytes(&mut Ctx::new(win, env, at), start)
}
