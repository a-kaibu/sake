//! dsound が他の DLL とプロセス全体に頼むこと。dsound の処理の関数が自分の状態 ([`super::Dsound`]) と
//! プロセスの核の外へ手を伸ばすのは、ここの関数を通すときだけ (規則 ctx-needs)。

use kome::{ObjectId, ThreadId};

use crate::end::End;
use crate::guest::{PageLen, Va};
use crate::win::ctx::Ctx;
use crate::win::kernel32::vm::Origin;

use super::Dsound;

/// 音のバッファのデータを置く `len` バイトの領域をゲストのメモリに確保する (kernel32 の仮想メモリ)。
///
/// # 契約
/// - 拒む: 確保できなければ `End` (尽きれば `Limit`)
/// - 後: 確保した領域の先頭 @test(sake::dsound dsound::the_dsound_scenario_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 確保する途中で止まる
///
/// 篩型で絞らない: 番地や語はどの値でも (ゲストのメモリを読み書きするだけ)
#[flux_rs::spec(fn(&mut Ctx<Dsound>, PageLen) -> Result<Va, End>)]
pub(super) fn allocate_sound(ctx: &mut Ctx<'_, '_, Dsound>, len: PageLen) -> Result<Va, End> {
    let (win, env) = ctx.whole();
    win.allocate(env, len, Origin::SoundBuffer)?.map_err(End::Limit)
}

/// [`allocate_sound`] で確保した領域を返す。
///
/// # 契約
/// - 前: `base` は [`allocate_sound`] の領域の先頭 @caller
/// - 拒む: 返せなければ `End`
/// - 後: 領域が無い @test(sake::dsound dsound::the_dsound_scenario_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 返す途中で止まる
pub(super) fn release_sound(ctx: &mut Ctx<'_, '_, Dsound>, base: Va) -> Result<(), End> {
    let (win, env) = ctx.whole();
    win.release(env, base)
}

/// 音の通知の入口 (winmm の通知のスレッドと同じ入口) から、バッファ `target` を引数に始まる通知の
/// スレッドと、それを起こす印を作る。
///
/// # 契約
/// - 拒む: 資源かスレッドを作れなければ `Limit`
/// - 後: 作って走れるスレッドと、立っていない起こす印 @test(sake::dsound dsound::the_dsound_scenario_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — スレッドを作る途中で止まる
///
/// 篩型で絞らない: 番地や語はどの値でも (ゲストのメモリを読み書きするだけ)
#[flux_rs::spec(fn(&mut Ctx<Dsound>, u32) -> Result<(ThreadId, ObjectId), End>)]
pub(super) fn spawn_notifier(ctx: &mut Ctx<'_, '_, Dsound>, target: u32) -> Result<(ThreadId, ObjectId), End> {
    let (win, env) = ctx.whole();
    let gate = crate::win::Windows::wave_service_gate();
    win.start_service(env, gate, target)
}
