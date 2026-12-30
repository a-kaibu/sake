//! 描画先の状態 (変換、滑らかさ、印、一インチの点の数、大きさ) を読み書きする方法。
//!
//! 状態を変える方法は、描いている間でなくてもよく、誤りを返さない。知らない番号は黙って捨てる (guest/d2dtarget.golden の
//! antialias・dots・matrix の行と、guest/d2dbegin.golden の saved・restored の行)。

use super::D2d1;
use sake::end::End;
use sake::guest::{Va, le_bytes};
use sake::win::Reply;
use sake::win::ctx::Ctx;

pub(super) mod view;

/// 二つの出力先 `outs` のうち NULL でない方に、印 `tags` の 64 ビットをそれぞれ書く。
///
/// # 契約
/// - 拒む: kome の失敗なら `End`
/// - 後: 書ければ `Ok`、触れられなければ access violation の答え @test(sake::guests d2dbegin::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<D2d1>, [Va; 2], [u32; 4]) -> Result<Result<(), Reply>, End>)]
pub(super) fn write_tags(ctx: &mut Ctx<'_, '_, D2d1>, [first, second]: [Va; 2], [a, b, c, d]: [u32; 4]) -> Result<Result<(), Reply>, End> {
    for (out, tag) in [(first, [a, b]), (second, [c, d])] {
        if out.get() == 0 {
            continue;
        }
        if let Err(raised) = ctx.write_or_raise(out, &le_bytes(&tag))? {
            return Ok(Err(raised));
        }
    }
    Ok(Ok(()))
}
