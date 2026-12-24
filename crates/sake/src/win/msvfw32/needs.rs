//! msvfw32 が他の DLL に頼むこと。msvfw32 の処理の関数が自分の状態 ([`super::Msvfw32`]) とプロセスの核の外へ手を伸ばすのは、
//! ここの関数を通すときだけ (規則 ctx-needs)。

use crate::end::End;
use crate::guest::Va;
use crate::win::Reply;
use crate::win::args::{Coord, Extent, Hdc, Number, RasterOp};
use crate::win::ctx::Ctx;

use super::Msvfw32;

/// gdi32 の StretchDIBits を引数 `args` で呼ぶ。
///
/// # 契約
/// - 拒む: gdi32 の `stretch_di_bits` の拒むものは `End`
/// - 後: gdi32 の StretchDIBits の答え @test(sake::guests drawdib::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — `stretch_di_bits` に従う
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (渡すだけ)
#[flux_rs::spec(fn(&mut Ctx<Msvfw32>, (Hdc, Coord, Coord, Extent, Extent, Coord, Coord, Extent, Extent, Va, Va, Number, RasterOp)) -> Result<Reply, End>)]
pub(super) fn stretch(ctx: &mut Ctx<'_, '_, Msvfw32>, args: (Hdc, Coord, Coord, Extent, Extent, Coord, Coord, Extent, Extent, Va, Va, Number, RasterOp)) -> Result<Reply, End> {
    let at = ctx.at();
    let (win, env) = ctx.whole();
    crate::win::gdi32::draw::stretch_di_bits(&mut Ctx::new(win, env, at), args)
}

/// DC `dc` の伸縮のモードを `mode` にする (gdi32 の SetStretchBltMode)。
///
/// # 契約
/// - 拒む: gdi32 の `set_stretch_blt_mode` の拒むもの (DC でないなど) は `End`
/// - 後: DC の伸縮のモードが `mode` @test(sake::guests drawdib::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — `set_stretch_blt_mode` に従う
///
/// 篩型で絞らない: 番号や語はどの値でも (渡すだけ)
#[flux_rs::spec(fn(&mut Ctx<Msvfw32>, Hdc, Number) -> Result<(), End>)]
pub(super) fn set_stretch_mode(ctx: &mut Ctx<'_, '_, Msvfw32>, dc: Hdc, mode: Number) -> Result<(), End> {
    let at = ctx.at();
    let (win, env) = ctx.whole();
    crate::win::gdi32::attrs::set_stretch_blt_mode(&mut Ctx::new(win, env, at), (dc, mode))?;
    Ok(())
}
