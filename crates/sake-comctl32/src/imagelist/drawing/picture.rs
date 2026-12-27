//! 描く前の像を作る: 表の色、混ぜる色、背景の下地。

use super::*;

/// 帯 `bitmap` の位置 `from` から始まる大きさ `size` の矩形の、帯に入る部分の大きさ。
///
/// # 契約
/// - 拒む: ビットマップでないハンドルは `End`
/// - 後: [`inside`] の大きさ @test(sake::guests imageramp::the_default_host_matches_windows)
pub(super) fn kept(ctx: &mut Ctx<'_, '_, Comctl32>, api: &'static str, bitmap: Hgdi, from: (i32, i32), size: Size<i32>) -> Result<(i32, i32), End> {
    let (width, height) = needs::strip_size(ctx, api, bitmap)?;
    let Size { width, height } = inside(Point { x: from.0, y: from.1 }, size, Size { width, height });
    Ok((width, height))
}

/// 作業用のビットマップに大きさ `size` を入れ、作り直したかを返す。
///
/// # 契約
/// - 後: [`Bench::grown`] なら大きさを覚えて真 @test(sake::guests imagework::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Comctl32>, (i32, i32)) -> bool)]
pub(super) fn benched(ctx: &mut Ctx<'_, '_, Comctl32>, size: (i32, i32)) -> bool {
    let grown = Bench(sized(ctx.dll().bench)).grown(sized(size));
    if let Some(Size { width, height }) = grown {
        ctx.dll_mut().bench = (width, height);
    }
    grown.is_some()
}

/// 16 ビットの帯の画像 `job` を、終わりの画像の次の枠で混ぜる。
///
/// # 契約
/// - 拒む: 読み書きできない帯と描けない DC は `End`
/// - 後: 前の色があればその色と、無ければマスクのある並びは描く先の画素と、無い並びは枠に残っていた画素と、いつも半分ずつ混ぜる。画像の枠か空いた枠から始まる描く大きさの矩形が帯に入らなければ、混ぜない (前の色が無ければ、マスクのある並びは描く先を写し、無い並びは作業用のビットマップを作り直した (`fresh`) ときだけ枠を黒にする) @test(sake::guests imagemix::the_default_host_matches_windows) @test(sake::guests imageramp::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Comctl32>, &str, (&List, bool), &Job, (i32, i32), u32) -> Result<Picture, End>)]
pub(super) fn spared(ctx: &mut Ctx<'_, '_, Comctl32>, api: &'static str, (list, fresh): (&List, bool), job: &Job, size: (i32, i32), fore: u32) -> Result<Picture, End> {
    let (from, _) = frame(job.index, list.size);
    let (to, _) = frame(list.count, list.size);
    let (width, height) = needs::strip_size(ctx, api, list.image)?;
    let within = |at: i32, length: i32, limit: u32| i64::from(at).saturating_add(i64::from(length)) <= i64::from(limit);
    let fits = [from, to].into_iter().all(|at| within(at.0, size.0, width) && within(at.1, size.1, height));
    if !fits && fore == CLR_NONE && fresh {
        needs::edit_strip(ctx, api, list.image, [to.0, to.1, size.0, size.1], |_, _, _| 0)?;
    }
    if fore == CLR_NONE && let Some(mask) = list.mask {
        needs::tint_strip(ctx, api, list.image, mask, Place { to, size, from }, under(CLR_NONE))?;
        needs::stamp_strip(ctx, api, Side::Bitmap(list.image), Side::Dc(job.dc), Place { to, size, from: job.at }, Stamp::Copy)?;
    }
    if fits {
        let (other, share) = if fore == CLR_NONE { (None, Share::Half) } else { (Some(under(fore)), share_of(job.style)) };
        needs::mix_strip(ctx, api, list.image, Place { to, size, from }, other, share)?;
    }
    Ok(Picture { bitmap: list.image, at: to, made: Made::Spare })
}

/// 並び `list` の混ぜた色表を、前の色 `fore` と割合 `share` で使うもの。
///
/// # 契約
/// - 拒む: 一度も混ぜていない (`blend` が `None`) 並びの前の色が CLR_NONE なら `None`
/// - 後: 前の色が覚えたもの (始めは CLR_NONE の黒) と同じなら覚えたまま、違えば新しい前の色と割合 @kani(imagelist_blend_kept) @test(sake::guests imagemix::the_default_host_matches_windows)
pub(in crate::imagelist) const fn blend_kept(blend: Option<Blend>, fore: u32, share: Share) -> Option<Blend> {
    let known = match blend {
        Some(blend) => blend.fore,
        None => CLR_NONE,
    };
    if fore == known { blend } else { Some(Blend { fore, share }) }
}

/// 色表のある帯の画像 `job` を、色表を混ぜて新しいビットマップに描く。
///
/// # 契約
/// - 拒む: ビットマップを作れないか写せなければ `End`
/// - 後: 帯の中の画素は、覚えた前の色 (CLR_NONE は白) と割合で混ぜた色、一度も混ぜていない色表と帯の外は黒。並びは [`blend_kept`] を覚える @test(sake::guests imagemix::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — ビットマップを作った後で止まる
#[flux_rs::spec(fn(&mut Ctx<Comctl32>, &str, (u32, &List), &Job, (i32, i32), u32) -> Result<Picture, End>)]
pub(super) fn tabled(ctx: &mut Ctx<'_, '_, Comctl32>, api: &'static str, (handle, list): (u32, &List), job: &Job, size: (i32, i32), fore: u32) -> Result<Picture, End> {
    let blend = blend_kept(list.blend, fore, share_of(job.style));
    if let Some(list) = ctx.dll_mut().lists.get_mut(&handle) {
        list.blend = blend;
    }
    let (from, _) = frame(job.index, list.size);
    let side = |value: i32| value.max(0).cast_unsigned();
    let bitmap = needs::make_strip(ctx, api, Grain::Screen, (side(size.0), side(size.1)))?;
    if let Some(Blend { fore, share }) = blend {
        let part = Place { to: (0, 0), size: kept(ctx, api, list.image, from, sized(size))?, from };
        let color = if fore == CLR_NONE { WHITE } else { under(fore) };
        needs::stamp_strip(ctx, api, Side::Bitmap(bitmap), Side::Bitmap(list.image), part, Stamp::Copy)?;
        needs::mix_strip(ctx, api, bitmap, Place { from: (0, 0), ..part }, Some(color), share)?;
    }
    Ok(Picture { bitmap, at: (0, 0), made: Made::Mixed })
}

/// 画像 `job` を前の色 `fore` (CLR_NONE なら無し) と混ぜた画像を作る。
///
/// # 契約
/// - 拒む: ビットマップを作れなければ `End`
/// - 後: 16 ビットの帯は [`spared`]、色表のある帯は [`tabled`]、他は大きさ `size` の新しいビットマップに [`speckled`] の画像がある @test(sake::guests imageextra::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — ビットマップを作った後で止まる
#[flux_rs::spec(fn(&mut Ctx<Comctl32>, &str, (u32, &List, bool), &Job, (i32, i32), u32) -> Result<Picture, End>)]
pub(super) fn blended(ctx: &mut Ctx<'_, '_, Comctl32>, api: &'static str, (handle, list, fresh): (u32, &List, bool), job: &Job, size: (i32, i32), fore: u32) -> Result<Picture, End> {
    match list.grain {
        Grain::Section(Depth::Rgb555) => return spared(ctx, api, (list, fresh), job, size, fore),
        Grain::Section(Depth::Indexed4 | Depth::Indexed8) => return tabled(ctx, api, (handle, list), job, size, fore),
        Grain::Section(Depth::Indexed1 | Depth::Rgb565 | Depth::Rgb24 | Depth::Rgb32) | Grain::Screen | Grain::Mono => {}
    }
    let (from, _) = frame(job.index, list.size);
    // 前の色が無ければ、並びの背景の色 (無ければ黒) を置く。
    let color = under(if fore == CLR_NONE { list.background } else { fore });
    let side = |value: i32| value.max(0).cast_unsigned();
    let bitmap = needs::make_strip(ctx, api, list.grain, (side(size.0), side(size.1)))?;
    let area = [from.0, from.1, size.0, size.1];
    let image = needs::strip_pixels(ctx, api, list.image, area)?;
    let mask = match list.mask {
        Some(mask) => needs::strip_pixels(ctx, api, mask, area)?,
        None => Vec::new(),
    };
    let mut masks = mask.into_iter();
    let mut pixels = image.into_iter();
    needs::edit_strip(ctx, api, bitmap, [0, 0, size.0, size.1], |x, y, _| {
        let covers = masks.next().flatten().is_some_and(|mask| mask & !TOP != 0);
        speckled(Point { x, y }, pixels.next().flatten(), covers, color)
    })?;
    Ok(Picture { bitmap, at: (0, 0), made: Made::Speckled })
}

/// 画像 `index` のマスクの写しを、帯の中の横と縦の和が奇数の画素を白くして、終わりの画像の次の枠に作る。
///
/// # 契約
/// - 拒む: 読み書きできない帯は `End`
/// - 後: マスクの帯の中の、枠の左上から大きさ `size` の矩形が、画像のマスクに、帯の左上から数えて横と縦の和が奇数の画素の白を足したもの (画像の枠からの矩形が帯の外に出る部分は変えない)。答えはその枠の左上 @test(sake::guests imageveil::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Comctl32>, &str, &List, Hgdi, u32, (i32, i32)) -> Result<(i32, i32), End>)]
pub(super) fn screened(ctx: &mut Ctx<'_, '_, Comctl32>, api: &'static str, list: &List, mask: Hgdi, index: u32, size: (i32, i32)) -> Result<(i32, i32), End> {
    let (from, _) = frame(index, list.size);
    let (to, _) = frame(list.count, list.size);
    let size = kept(ctx, api, mask, from, sized(size))?;
    needs::stamp_strip(ctx, api, Side::Bitmap(mask), Side::Bitmap(mask), Place { to, size, from }, Stamp::Copy)?;
    needs::edit_strip(ctx, api, mask, [to.0, to.1, size.0, size.1], |x, y, old| if (x ^ y) & 1 == 0 { old } else { !TOP })?;
    Ok(to)
}
