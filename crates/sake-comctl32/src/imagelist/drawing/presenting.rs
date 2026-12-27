//! 作った像を描く先へ出す。

use super::*;

/// 写し `canvas` の左上からを、`drawn` の描く先と大きさで `onto` に描き、写しを消す。
///
/// # 契約
/// - 拒む: 描けない DC と写せないビットマップは `End`
/// - 後: `stamp` で描き、`canvas` のビットマップは無い @test(sake::guests imageextra::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Comctl32>, &str, Side, Hgdi, Place, Stamp) -> Result<(), End>)]
pub(super) fn show(ctx: &mut Ctx<'_, '_, Comctl32>, api: &'static str, onto: Side, canvas: Hgdi, drawn: Place, stamp: Stamp) -> Result<(), End> {
    needs::stamp_strip(ctx, api, onto, Side::Bitmap(canvas), Place { from: (0, 0), ..drawn }, stamp)?;
    needs::delete_bitmap(ctx, canvas)
}

/// 画像 `picture` の写しで、マスク `mask` の白い画素を `color` にしたもの (使う側が消す)。
///
/// # 契約
/// - 拒む: ビットマップを作れないか写せなければ `End`
/// - 後: 大きさが `veil` と同じ新しいビットマップ。画像のビットマップの外は、`ground` があればその描く先の画素、無ければ黒 @test(sake::guests imageextra::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — ビットマップを作った後で止まる
#[flux_rs::spec(fn(&mut Ctx<Comctl32>, &str, Picture, (Hgdi, Option<&Job>), Place, Rgb) -> Result<Hgdi, End>)]
pub(super) fn veiled(ctx: &mut Ctx<'_, '_, Comctl32>, api: &'static str, picture: Picture, (mask, ground): (Hgdi, Option<&Job>), veil: Place, color: Rgb) -> Result<Hgdi, End> {
    let canvas = canvas_of(ctx, api, picture, ground, veil.size)?;
    needs::tint_strip(ctx, api, canvas, mask, Place { to: (0, 0), ..veil }, color)?;
    Ok(canvas)
}

/// 画像 `picture` の、大きさ `size` の写し (使う側が消す)。
///
/// # 契約
/// - 拒む: ビットマップを作れないか写せなければ `End`
/// - 後: 画面と同じ形の新しいビットマップで、画像のビットマップの外は、`ground` があればその描く先の画素、無ければ黒 @test(sake::guests imagemix::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — ビットマップを作った後で止まる
#[flux_rs::spec(fn(&mut Ctx<Comctl32>, &str, Picture, Option<&Job>, (i32, i32)) -> Result<Hgdi, End>)]
pub(super) fn canvas_of(ctx: &mut Ctx<'_, '_, Comctl32>, api: &'static str, picture: Picture, ground: Option<&Job>, size: (i32, i32)) -> Result<Hgdi, End> {
    let positive = |value: i32| value.max(0).cast_unsigned();
    let canvas = needs::make_strip(ctx, api, Grain::Screen, (positive(size.0), positive(size.1)))?;
    if let Some(job) = ground {
        needs::stamp_strip(ctx, api, Side::Bitmap(canvas), Side::Dc(job.dc), Place { to: (0, 0), size, from: job.at }, Stamp::Copy)?;
    }
    needs::stamp_strip(ctx, api, Side::Bitmap(canvas), Side::Bitmap(picture.bitmap), Place { to: (0, 0), size, from: picture.at }, Stamp::Copy)?;
    Ok(canvas)
}
