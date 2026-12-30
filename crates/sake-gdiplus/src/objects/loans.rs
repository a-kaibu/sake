//! オブジェクトを与える・借りる・返す関数。

use super::*;

/// 新しい物 `object` を表に加え、ポインタを `out` へ書く。
///
/// # 契約
/// - 拒む: [`upcoming`] の拒むもの
/// - 後: ポインタを書いて Ok。書けなければ access violation で、物は作らない @test(sake::guests gdipmat::the_default_host_matches_windows)
pub(crate) fn give_object<T: Object>(ctx: &mut Ctx<'_, '_, Gdiplus>, api: &'static str, object: T, out: Va) -> Result<Reply, End> {
    let (handle, next) = upcoming(ctx, api)?;
    if let Err(reply) = ctx.write_or_raise(out, &handle.to_le_bytes())? {
        return Ok(reply);
    }
    let objects = &mut ctx.dll_mut().objects;
    objects.made = next;
    T::table_mut(objects).insert(handle, object);
    Ok(Status::Ok.reply())
}

/// 物を作れなかった関数の答え: NULL を `out` へ書いて `status`。
///
/// # 契約
/// - 拒む: kome の失敗なら `End`
/// - 後: NULL を書いて `status`。書けなければ access violation @test(sake::guests gdippath::the_default_host_matches_windows)
pub(crate) fn give_nothing(ctx: &mut Ctx<'_, '_, Gdiplus>, status: Status, out: Va) -> Result<Reply, End> {
    Ok(Reply::after(ctx.write_or_raise(out, &[0; 4])?, status.reply()))
}
