//! ole32 が他の DLL とプロセス全体に頼むこと。ole32 の処理の関数が自分の状態 ([`super::Ole32`]) と
//! プロセスの核の外へ手を伸ばすのは、ここの関数を通すときだけ (規則 ctx-needs)。

use crate::end::End;
use crate::win::ctx::Ctx;
use crate::win::kernel32::global;

use super::Ole32;

/// 動かせるブロック `handle` の中身の場所と頼まれた大きさ (kernel32 のブロックの表)。
///
/// # 契約
/// - 拒む: 動かせるブロックでない手、捨てたブロックなら `End`
/// - 後: 中身のヒープのブロックの場所と頼まれた大きさ @test(sake::guests olepicture::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — kernel32 の文脈を借りるだけで、ブロックの表は変えない
///
/// 篩型で絞らない: 番地や語はどの値でも (ゲストのメモリを読み書きするだけ)
#[flux_rs::spec(fn(&mut Ctx<Ole32>, &str, u32) -> Result<(u32, u32), End>)]
pub(super) fn moveable_contents(ctx: &mut Ctx<'_, '_, Ole32>, api: &'static str, handle: u32) -> Result<(u32, u32), End> {
    let at = ctx.at();
    let (win, env) = ctx.whole();
    global::moveable_contents(&Ctx::new(win, env, at), api, handle)
}

/// 動かせるブロック `handle` を GlobalFree と同じく解放する (流れの Release の fDeleteOnRelease)。
///
/// # 契約
/// - 拒む: 動かせるブロックでない手なら `End`
/// - 後: ブロックを解放した。最後のエラーは変えない @test(sake::guests olepicture::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 確かめた後で解放の途中で止まる
///
/// 篩型で絞らない: 番地や語はどの値でも (ゲストのメモリを読み書きするだけ)
#[flux_rs::spec(fn(&mut Ctx<Ole32>, &str, u32) -> Result<(), End>)]
pub(super) fn free_moveable(ctx: &mut Ctx<'_, '_, Ole32>, api: &'static str, handle: u32) -> Result<(), End> {
    let at = ctx.at();
    let (win, env) = ctx.whole();
    global::free_moveable(&mut Ctx::new(win, env, at), api, handle)
}
