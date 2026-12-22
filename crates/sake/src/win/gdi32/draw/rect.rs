//! 矩形の塗り: FillRect・FrameRect・InvertRect。

use crate::win::cases::Gdi32Case;
use super::*;
use crate::win::ctx::Ctx;
use crate::win::gdi32::Gdi;

/// user32 の FrameRect: 論理の矩形の枠を渡したブラシで塗る (幅は 1 画素、右と下の端は含まない)。
///
/// # 契約
/// - 拒む: DC でない、ブラシでないハンドル、`fill` の拒むものは `End`
/// - 後: 枠をブラシで PATCOPY して 1。読めない RECT は access violation の答え (+0xc の語から読む — membad プローブの framer)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — RECT を読むために借りるか、`fill` に従う
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdi>, (u32, u32, u32)) -> Result<Reply, End>)]
pub(crate) fn frame_rect(ctx: &mut Ctx<'_, '_, Gdi>, (dc, rect, brush): (u32, u32, u32)) -> Result<Reply, End> {
    const API: &str = "FrameRect";
    let at = ctx.at();
    let target = draw_target(ctx, API, dc)?;
    let brush = ctx.dll().brush(Hgdi(brush)).ok_or(unsupported(API, Gdi32Case::NotBrush))?;
    // 実機は矩形を +0xc の語から読み、読めなければ access violation (membad プローブの framer.null/in_one/edge)。
    let [left, top, right, bottom] = match crate::win::api::read_rect_bottom_first(ctx.core().process, ctx.env(), at, rect)? {
        Ok(words) => words,
        Err(reply) => return Ok(reply),
    };
    // 実機は逆の矩形だと FALSE で何も描かない (kikizake lines-32 の framerect-0)。
    if right < left || bottom < top {
        return Ok(Reply::Return(FALSE));
    }
    let (l, t) = target.dc.device(left, top);
    let (r, b) = target.dc.device(right, bottom);
    let one = 1i64;
    let areas = [
        Area { left: l, top: t, right: r, bottom: t.checked_add(one).ok_or(state("矩形の枠"))? },
        Area { left: l, top: b.checked_sub(one).ok_or(state("矩形の枠"))?, right: r, bottom: b },
        Area { left: l, top: t.checked_add(one).ok_or(state("矩形の枠"))?, right: l.checked_add(one).ok_or(state("矩形の枠"))?, bottom: b.checked_sub(one).ok_or(state("矩形の枠"))? },
        Area { left: r.checked_sub(one).ok_or(state("矩形の枠"))?, top: t.checked_add(one).ok_or(state("矩形の枠"))?, right: r, bottom: b.checked_sub(one).ok_or(state("矩形の枠"))? },
    ];
    for area in areas {
        fill(ctx, API, &target, area, brush, PATCOPY)?;
    }
    Ok(Reply::Return(1))
}

/// user32 の InvertRect: 論理の矩形の画素を反転する (右と下の端は含まない)。
///
/// # 契約
/// - 拒む: DC でない、`paint` の拒むものは `End`
/// - 後: 矩形の画素をビットごとに反転して 1。読めない RECT は access violation の答え (+0xc の語から読む — membad プローブの invertr)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — RECT を読むために借りるか、`paint` に従う
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdi>, (u32, u32)) -> Result<Reply, End>)]
pub(crate) fn invert_rect(ctx: &mut Ctx<'_, '_, Gdi>, (dc, rect): (u32, u32)) -> Result<Reply, End> {
    const API: &str = "InvertRect";
    let at = ctx.at();
    if dc == 0 {
        return Ok(Reply::Return(FALSE));
    }
    let target = draw_target(ctx, API, dc)?;
    // 実機は矩形を +0xc の語から読み、読めなければ access violation (membad プローブの invertr.null/in_one/edge)。
    let [mut left, mut top, mut right, mut bottom] = match crate::win::api::read_rect_bottom_first(ctx.core().process, ctx.env(), at, rect)? {
        Ok(words) => words,
        Err(reply) => return Ok(reply),
    };
    // 実機は逆の矩形でも 1 を返す (kikizake lines-32 の invertrect-1)。FillRect と同じく正規化して反転する。
    if right < left {
        std::mem::swap(&mut left, &mut right);
    }
    if bottom < top {
        std::mem::swap(&mut top, &mut bottom);
    }
    let (l, t) = target.dc.device(left, top);
    let (r, b) = target.dc.device(right, bottom);
    let area = Area { left: l, top: t, right: r, bottom: b };
    for part in target.clip.intersect(area).areas() {
        paint(ctx, &target.pixels, *part, |_, _, old| Ok(!old))?;
    }
    Ok(Reply::Return(1))
}

/// user32 の FillRect: 選んでいないブラシで論理の矩形を塗る (PATCOPY)。
///
/// # 契約
/// - 拒む: DC でない、システムの色の番号かブラシでないハンドル、読めない RECT、`fill` の拒むものは `End`
/// - 後: 論理の矩形を装置の座標にし、渡したブラシで PATCOPY して 1
/// - 変える: ctx
/// - 失敗: 変えうる ctx — RECT を読むために借りるか、`fill` に従う
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdi>, (u32, u32, u32)) -> Result<Reply, End>)]
pub(crate) fn fill_rect(ctx: &mut Ctx<'_, '_, Gdi>, (dc, rect, brush): (u32, u32, u32)) -> Result<Reply, End> {
    const API: &str = "FillRect";
    let target = draw_target(ctx, API, dc)?;
    if brush <= SYSTEM_COLORS {
        return Err(unsupported(API, Gdi32Case::SystemColorBrush));
    }
    let brush = ctx.dll().brush(Hgdi(brush)).ok_or(unsupported(API, Gdi32Case::NotBrush))?;
    // 実機は逆の矩形を正規化して塗る (kikizake lines-32 の fillrect-2・fillrect-23)。
    let [left, top, right, bottom] = read_rect_normalized(ctx, API, rect)?;
    let (x0, y0) = target.dc.device(left, top);
    let (x1, y1) = target.dc.device(right, bottom);
    fill(ctx, API, &target, Area { left: x0, top: y0, right: x1, bottom: y1 }, brush, PATCOPY)?;
    Ok(Reply::Return(1))
}
