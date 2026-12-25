//! usp10 が他の DLL とプロセス全体に頼むこと。usp10 の処理の関数が自分の状態 ([`super::Usp10`]) と
//! プロセスの核の外へ手を伸ばすのは、ここの関数を通すときだけ (規則 ctx-needs)。

use crate::end::End;
use crate::guest::{PageLen, Va};
use crate::win::ctx::Ctx;
use crate::win::gdi32::text::measured::MeasuredFont;
use crate::win::kernel32::vm::Origin;

use super::Usp10;

/// 文字の種類の表と SCRIPT_CACHE を置く領域 (粒度一つ) をゲストのメモリに確保する (kernel32 の仮想メモリ)。
///
/// # 契約
/// - 拒む: 確保できなければ `End` (尽きれば `Limit`)
/// - 後: 確保した領域の先頭 @test(sake::guests dxfont::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 確保する途中で止まる
///
/// 篩型で絞らない: 番地はどの値でも (確保するだけ)
#[flux_rs::spec(fn(&mut Ctx<Usp10>) -> Result<Va, End>)]
pub(super) fn allocate_tables(ctx: &mut Ctx<'_, '_, Usp10>) -> Result<Va, End> {
    let (win, env) = ctx.whole();
    win.allocate(env, PageLen::GRANULE, Origin::ScriptTables)?.map_err(End::Limit)
}

/// DC `dc` に選んだ、寸法を全て測ったフォント (gdi32 の選んだ物)。
///
/// # 契約
/// - 拒む: DC でないか、測っていないフォントなら `None`
/// - 後: 今の ANSI コードページで測ったフォントの値 @test(sake::guests dxfont::the_default_host_matches_windows)
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: ハンドルはどの値でも (表を引くだけ)
#[flux_rs::spec(fn(&Ctx<Usp10>, u32) -> Option<&MeasuredFont>)]
pub(super) fn measured_font(ctx: &Ctx<'_, '_, Usp10>, dc: u32) -> Option<&'static MeasuredFont> {
    ctx.view().gdi32.measured_font(dc, ctx.core().code_page)
}
