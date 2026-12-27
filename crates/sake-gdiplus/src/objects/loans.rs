//! オブジェクトを与える・借りる・返す関数。

use super::*;

/// 新しい物 `object` を表に加える。
///
/// # 契約
/// - 拒む: [`upcoming`] の拒むもの
/// - 後: 新しい物のポインタ @test(sake::guests gdipfmt::the_default_host_matches_windows)
#[flux_rs::spec(fn<T>(&mut Ctx<Gdiplus>, &str, T) -> Result<u32, End>)]
pub(crate) fn adopt<T: Object>(ctx: &mut Ctx<'_, '_, Gdiplus>, api: &'static str, object: T) -> Result<u32, End> {
    let (handle, next) = upcoming(ctx, api)?;
    let objects = &mut ctx.dll_mut().objects;
    objects.made = next;
    T::table_mut(objects).insert(handle, object);
    Ok(handle)
}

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

/// 渡した共有の並べ方のポインタ。
///
/// # 契約
/// - 拒む: まだ渡していなければ `None`
/// - 後: 前に渡したポインタ @test(sake::guests gdipfmt::the_default_host_matches_windows)
pub(crate) fn held_generic(ctx: &Ctx<'_, '_, Gdiplus>, which: Generic) -> Option<u32> {
    ctx.dll().objects.generics.get(&which).copied()
}

/// ポインタ `handle` は共有の並べ方か。
///
/// # 契約
/// - 後: 渡した共有の並べ方のポインタなら真 @test(sake::guests gdipfmt::the_default_host_matches_windows)
pub(crate) fn is_generic(ctx: &Ctx<'_, '_, Gdiplus>, handle: u32) -> bool {
    ctx.dll().objects.generics.values().any(|generic| *generic == handle)
}

/// 共有の並べ方を表に加える。
///
/// # 契約
/// - 拒む: [`adopt`] の拒むもの
/// - 後: 作ったときの値の共有の並べ方のポインタ @test(sake::guests gdipfmt::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, &str, Generic) -> Result<u32, End>)]
pub(crate) fn adopt_generic(ctx: &mut Ctx<'_, '_, Gdiplus>, api: &'static str, which: Generic) -> Result<u32, End> {
    let handle = adopt(ctx, api, Format::shared(which))?;
    ctx.dll_mut().objects.generics.insert(which, handle);
    Ok(handle)
}

/// 物を作れなかった関数の答え: NULL を `out` へ書いて `status`。
///
/// # 契約
/// - 拒む: kome の失敗なら `End`
/// - 後: NULL を書いて `status`。書けなければ access violation @test(sake::guests gdippath::the_default_host_matches_windows)
pub(crate) fn give_nothing(ctx: &mut Ctx<'_, '_, Gdiplus>, status: Status, out: Va) -> Result<Reply, End> {
    Ok(Reply::after(ctx.write_or_raise(out, &[0; 4])?, status.reply()))
}

/// ポインタ `handle` の物を書き換えるために借りる。
///
/// # 契約
/// - 拒む: [`held_object`] の拒むもの
/// - 後: NULL なら InvalidParameter、他はその物 @test(sake::guests gdipcap::the_default_host_matches_windows)
#[flux_rs::spec(fn<T>(&mut Ctx<Gdiplus>, &str, u32) -> Result<Result<&mut T, Status>, End>)]
pub(crate) fn held_mut<'ctx, T: Object>(ctx: &'ctx mut Ctx<'_, '_, Gdiplus>, api: &'static str, handle: u32) -> Result<Result<&'ctx mut T, Status>, End> {
    if handle == 0 {
        return Ok(Err(Status::InvalidParameter));
    }
    match T::table_mut(&mut ctx.dll_mut().objects).get_mut(&handle) {
        Some(object) => Ok(Ok(object)),
        None => Err(unsupported(api, GdiplusCase::UnknownObject)),
    }
}

/// 二つの出力先に順に一語ずつ書いて Ok。
///
/// # 契約
/// - 後: 両方に書いて Ok。書けなければ access violation @test(sake::guests gdipgfx::the_default_host_matches_windows) @test(sake::guests gdipcodec::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 一つ目を書いた後で止まる
pub(crate) fn tell_pair(ctx: &mut Ctx<'_, '_, Gdiplus>, [first, second]: [(Va, u32); 2]) -> Result<Reply, End> {
    if let Err(reply) = ctx.write_or_raise(first.0, &first.1.to_le_bytes())? {
        return Ok(reply);
    }
    Ok(Reply::after(ctx.write_or_raise(second.0, &second.1.to_le_bytes())?, Status::Ok.reply()))
}

/// ポインタ `handle` の物についての 32 ビットの答え `ask` を `out` へ書く。
///
/// # 契約
/// - 拒む: [`held_object`] の拒むもの、`ask` の `End`
/// - 後: 物か `out` が NULL なら InvalidParameter、他は答えを書いて Ok。書けなければ access violation @test(sake::guests gdipcap::the_default_host_matches_windows)
#[flux_rs::spec(fn<T, F>(&mut Ctx<Gdiplus>, &str, u32, Va, F) -> Result<Reply, End>)]
pub(crate) fn tell<T: Object, F: FnOnce(&T) -> Result<u32, End>>(ctx: &mut Ctx<'_, '_, Gdiplus>, api: &'static str, handle: u32, out: Va, ask: F) -> Result<Reply, End> {
    if handle == 0 || out.get() == 0 {
        return Ok(Status::InvalidParameter.reply());
    }
    let Some(object) = T::table(&ctx.dll().objects).get(&handle) else { return Err(unsupported(api, GdiplusCase::UnknownObject)) };
    let word = ask(object)?;
    Ok(Reply::after(ctx.write_or_raise(out, &word.to_le_bytes())?, Status::Ok.reply()))
}

/// ポインタ `handle` の物を消す。
///
/// # 契約
/// - 拒む: [`held_object`] の拒むもの
/// - 後: NULL なら InvalidParameter、他は消して Ok @test(sake::guests gdipmat::the_default_host_matches_windows)
#[flux_rs::spec(fn<T>(&mut Ctx<Gdiplus>, &str, u32) -> Result<Reply, End>)]
pub(crate) fn discard_object<T: Object>(ctx: &mut Ctx<'_, '_, Gdiplus>, api: &'static str, handle: u32) -> Result<Reply, End> {
    if let Err(status) = held_mut::<T>(ctx, api, handle)? {
        return Ok(status.reply());
    }
    T::table_mut(&mut ctx.dll_mut().objects).remove(&handle);
    Ok(Status::Ok.reply())
}

/// ゲストの `rows` から `count` 個の、32 ビットの値 `N` 個の組を読む。
///
/// # 契約
/// - 拒む: 組が [`MOST_POINTS`] より多ければ `ManyPoints`、kome の失敗なら `End`
/// - 後: 触れられない値があれば access violation の答え、他は組の並び @test(sake::guests gdippath::the_default_host_matches_windows) @test(sake::guests gdipfmt::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 読むために借りる。ゲストの状態は変えない
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, &str, (Va, usize)) -> Result<Result<Vec<[u32; _]>, Reply>, End>)]
pub(crate) fn read_rows<const N: usize>(ctx: &mut Ctx<'_, '_, Gdiplus>, api: &'static str, (rows, count): (Va, usize)) -> Result<Result<Vec<[u32; N]>, Reply>, End> {
    if count > MOST_POINTS {
        return Err(unsupported(api, GdiplusCase::ManyPoints));
    }
    let read = abi::batch(ctx.process(), ctx.env(), |memory| {
        let mut copy = Vec::new();
        let mut at = rows;
        for _ in 0..count {
            let mut row = [0; N];
            for word in &mut row {
                *word = memory.read_u32(at)?;
                at = at.wrapping_add(4);
            }
            copy.push(row);
        }
        Ok(copy)
    })?;
    Ok(ctx.or_raise(read))
}

/// ゲストの `points` から `count` 個の点を読む。数は `real` で REAL に直す。
///
/// # 契約
/// - 拒む: [`read_rows`] の拒むもの
/// - 後: 触れられない点があれば access violation の答え、他は点の並び @test(sake::guests gdippath::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 読むために借りる。ゲストの状態は変えない
#[flux_rs::spec(fn(&mut Ctx<Gdiplus>, &str, (Va, usize), fn(u32) -> Real) -> Result<Result<Vec<Point>, Reply>, End>)]
pub(crate) fn read_points(ctx: &mut Ctx<'_, '_, Gdiplus>, api: &'static str, points: (Va, usize), real: fn(u32) -> Real) -> Result<Result<Vec<Point>, Reply>, End> {
    let rows = read_rows(ctx, api, points)?;
    Ok(rows.map(|rows| rows.into_iter().map(|[x, y]| Point { x: real(x), y: real(y) }).collect()))
}
