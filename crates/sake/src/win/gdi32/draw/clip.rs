//! 原点と clip: SetViewportOrgEx・SetWindowOrgEx・IntersectClipRect・PtVisible・RectVisible・OffsetClipRgn・ExcludeClipRect・GetClipBox・SelectClipRgn・ExtSelectClipRgn・GetClipRgn・GdiFlush と背景の消去。

use crate::win::cases::Gdi32Case;
use super::*;
use crate::win::ctx::Ctx;
use crate::win::gdi32::Gdi;

/// 原点の種類。
#[derive(Clone, Copy, Debug)]
pub(super) enum Origin {
    Viewport,
    Window,
}

/// # 契約
/// - 拒む: DC でないか、書けない POINT なら `End`
/// - 後: 前の原点を (POINT があれば) 書き、ビューポートかウィンドウの原点を (x, y) にして TRUE
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる。原点は変えない
/// - 順序: 前の原点を書いてから原点を変える
///
/// 篩型で絞らない: 番地や語はどの値でも (ゲストのメモリを読み書きするだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdi>, &str, Origin, [u32; 4]) -> Result<Reply, End>)]
pub(super) fn set_origin(ctx: &mut Ctx<'_, '_, Gdi>, api: &'static str, which: Origin, [dc, x, y, old]: [u32; 4]) -> Result<Reply, End> {
    let previous = {
        let current = dc_ref_of(ctx.dll(), api, dc)?;
        match which {
            Origin::Viewport => current.viewport,
            Origin::Window => current.window,
        }
    };
    if old != 0 {
        let bytes: Vec<u8> = crate::guest::le_bytes(&[previous.0, previous.1]);
        abi::write_bytes(ctx.core().process, ctx.env(), Va::new(old), &bytes).or_unsupported(api, Gdi32Case::UnwritablePoint)?;
    }
    let slot = ctx.dll_mut().dc_state_mut(Hgdi(dc)).ok_or(state("DC が無い"))?;
    let value = (x.cast_signed(), y.cast_signed());
    match which {
        Origin::Viewport => slot.viewport = value,
        Origin::Window => slot.window = value,
    }
    Ok(Reply::Return(TRUE))
}

/// # 契約
/// - 拒む: `set_origin` に従う
/// - 後: ビューポートの原点を変える (`set_origin`)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — `set_origin` に従う
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdi>, (u32, u32, u32, u32)) -> Result<Reply, End>)]
pub(in crate::win::gdi32) fn set_viewport_org_ex(ctx: &mut Ctx<'_, '_, Gdi>, (dc, x, y, old): (u32, u32, u32, u32)) -> Result<Reply, End> {
    set_origin(ctx, "SetViewportOrgEx", Origin::Viewport, [dc, x, y, old])
}

/// # 契約
/// - 拒む: `set_origin` に従う
/// - 後: ウィンドウの原点を変える (`set_origin`)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — `set_origin` に従う
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdi>, (u32, u32, u32, u32)) -> Result<Reply, End>)]
pub(in crate::win::gdi32) fn set_window_org_ex(ctx: &mut Ctx<'_, '_, Gdi>, (dc, x, y, old): (u32, u32, u32, u32)) -> Result<Reply, End> {
    set_origin(ctx, "SetWindowOrgEx", Origin::Window, [dc, x, y, old])
}

/// 原点の POINT のバイト列。
///
/// # 契約
/// - 後: x と y を下の桁から並べた 8 バイト @kani(gdi_origin_bytes)
///
/// 篩型で絞らない: 座標はどの値でも (並べるだけ)
#[flux_rs::spec(fn((i32, i32)) -> [u8; _])]
pub(in crate::win::gdi32) const fn origin_bytes((x, y): (i32, i32)) -> [u8; 8] {
    let ([a, b, c, d], [e, f, g, h]) = (x.to_le_bytes(), y.to_le_bytes());
    [a, b, c, d, e, f, g, h]
}

/// # 契約
/// - 拒む: NULL でも DC でもないハンドル、NULL でない書けない POINT なら `End`
/// - 後: ウィンドウの原点を POINT に書いて TRUE。NULL の DC か NULL の POINT なら何も書かず FALSE (どれも最後のエラーは変えない) @test(sake::guests formstay::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdi>, (u32, u32)) -> Result<Reply, End>)]
pub(in crate::win::gdi32) fn get_window_org_ex(ctx: &mut Ctx<'_, '_, Gdi>, (dc, point): (u32, u32)) -> Result<Reply, End> {
    const API: &str = "GetWindowOrgEx";
    if dc == 0 || point == 0 {
        return Ok(Reply::Return(FALSE));
    }
    let bytes = origin_bytes(dc_ref_of(ctx.dll(), API, dc)?.window);
    abi::write_bytes(ctx.core().process, ctx.env(), Va::new(point), &bytes).or_unsupported(API, Gdi32Case::UnwritablePoint)?;
    Ok(Reply::Return(TRUE))
}

/// クリップ用の対角の 2 点を、装置の座標で左上と右下にそろえる。
///
/// # 契約
/// - 後: 2 点の順序に依らない装置上の矩形
///
/// 篩型で絞らない: 番号や語はどの値でも (表を引くか写すだけ)
#[flux_rs::spec(fn(&DcState, [i32; 4]) -> Area)]
pub(super) fn clip_rect(dc: &DcState, [x0, y0, x1, y1]: [i32; 4]) -> Area {
    let (x0, y0) = dc.device(x0, y0);
    let (x1, y1) = dc.device(x1, y1);
    Area { left: x0.min(x1), top: y0.min(y1), right: x0.max(x1), bottom: y0.max(y1) }
}

/// # 契約
/// - 拒む: DC でなければ `End`
/// - 後: 矩形を装置の座標にして clip と交差する。初回は常に COMPLEXREGION。既存 clip との重なりが空で、
///   矩形が空か既存 clip が単一矩形でなければ NULLREGION、それ以外は COMPLEXREGION
/// - 変える: ctx
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdi>, (u32, u32, u32, u32, u32)) -> Result<Reply, End>)]
pub(in crate::win::gdi32) fn intersect_clip_rect(ctx: &mut Ctx<'_, '_, Gdi>, (dc, left, top, right, bottom): (u32, u32, u32, u32, u32)) -> Result<Reply, End> {
    let current = dc_ref_of(ctx.dll(), "IntersectClipRect", dc)?;
    let rect = clip_rect(current, [left, top, right, bottom].map(u32::cast_signed));
    // kikizake GDI.CLIP.AGAIN — 戻り値には更新前の clip の形も効く。
    let (clip, code) = if let Some(old) = &current.clip {
        let clip = clip_to_rect(old, rect);
        let null = clip.is_empty() && (rect.is_empty() || complexity(old) != SIMPLEREGION);
        (clip, if null { NULLREGION } else { COMPLEXREGION })
    } else {
        (Region::rect(rect), COMPLEXREGION)
    };
    ctx.dll_mut().dc_state_mut(Hgdi(dc)).ok_or(state("DC が無い"))?.clip = Some(clip);
    Ok(Reply::Return(code))
}

/// DC `dc` の見える領域 — 面の全体をシステムの clip と DC の clip で切ったもの。
///
/// # 契約
/// - 拒む: DC でない、画面の DC、面の大きさが分からなければ `End`
/// - 後: DC の状態、面の範囲 (装置の座標)、見える領域
/// - 変える: なし
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: ハンドルはどの値でも (表を引くだけ)
#[flux_rs::spec(fn(&Ctx<Gdi>, &str, u32) -> Result<(&DcState, Area, Region), End>)]
fn visible<'a>(ctx: &'a Ctx<'_, '_, Gdi>, api: &'static str, dc: u32) -> Result<(&'a DcState, Area, Region), End> {
    let current = dc_ref_of(ctx.dll(), api, dc)?;
    let bounds = surface_bounds(ctx, api, current)?;
    Ok((current, bounds, clipped(current, bounds)))
}

/// gdi32 の PtVisible: 点が見えるか (clip と面の範囲の重なりの中か)。
///
/// 実機で測った規則 (guest/gdiclip.golden): 面の範囲と clip の重なりの中なら 1。左端・上端を含み、
/// 右端・下端は含まない。NULL の DC は 0xffffffff (-1)。
///
/// # 契約
/// - 拒む: DC でない (NULL 以外)、画面の DC、面の大きさが分からなければ `End`
/// - 後: 点が見えるなら 1、見えなければ 0。NULL の DC は 0xffffffff
/// - 変える: なし
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdi>, (u32, u32, u32)) -> Result<Reply, End>)]
pub(in crate::win::gdi32) fn pt_visible(ctx: &mut Ctx<'_, '_, Gdi>, (dc, x, y): (u32, u32, u32)) -> Result<Reply, End> {
    const API: &str = "PtVisible";
    if dc == 0 {
        return Ok(Reply::Return(0xffff_ffff));
    }
    let (current, _, region) = visible(ctx, API, dc)?;
    let (px, py) = current.device(x.cast_signed(), y.cast_signed());
    let inside = region.contains(px, py);
    Ok(Reply::Return(u32::from(inside)))
}

/// gdi32 の RectVisible: 矩形が少しでも見えるか。
///
/// 実機で測った規則 (guest/gdiclip.golden): 重なりが少しでもあれば 1。NULL の DC は 0xffffffff、NULL の RECT なら 0。
///
/// # 契約
/// - 拒む: DC でない (NULL 以外)、読めない RECT、画面の DC、面の大きさが分からなければ `End`
/// - 後: 少しでも見えるなら 1。NULL の DC は 0xffffffff、NULL の RECT なら 0
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 読むために借りる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdi>, (u32, u32)) -> Result<Reply, End>)]
pub(in crate::win::gdi32) fn rect_visible(ctx: &mut Ctx<'_, '_, Gdi>, (dc, rect): (u32, u32)) -> Result<Reply, End> {
    let at = ctx.at();
    const API: &str = "RectVisible";
    if dc == 0 {
        return Ok(Reply::Return(0xffff_ffff));
    }
    if rect == 0 {
        return Ok(Reply::Return(0));
    }
    let Ok([left, top, right, bottom]) = crate::win::api::read_rect_16(ctx.core().process, ctx.env(), at, rect)? else { return Err(unsupported(API, Gdi32Case::UnreadableRect)) };
    let (current, _, region) = visible(ctx, API, dc)?;
    let query = clip_rect(current, [left, top, right, bottom]);
    Ok(Reply::Return(u32::from(region.overlaps_rect(query))))
}

/// gdi32 の OffsetClipRgn: clip をずらす。
///
/// 実機で測った規則 (guest/gdiclip.golden): ずらした後の複雑さを返す。NULL の DC は 0。
///
/// # 契約
/// - 拒む: DC でない (NULL 以外) なら `End`
/// - 後: clip をずらして複雑さを返す。clip が無ければ SIMPLEREGION。NULL の DC は 0
/// - 変える: ctx
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdi>, (u32, u32, u32)) -> Result<Reply, End>)]
pub(in crate::win::gdi32) fn offset_clip_rgn(ctx: &mut Ctx<'_, '_, Gdi>, (dc, x, y): (u32, u32, u32)) -> Result<Reply, End> {
    const API: &str = "OffsetClipRgn";
    if dc == 0 {
        return Ok(Reply::Return(0));
    }
    let Some(clip) = &dc_ref_of(ctx.dll(), API, dc)?.clip else { return Ok(Reply::Return(SIMPLEREGION)) };
    let moved = clip.offset(i64::from(x.cast_signed()), i64::from(y.cast_signed()));
    let code = complexity(&moved);
    ctx.dll_mut().dc_state_mut(Hgdi(dc)).ok_or(state("DC が無い"))?.clip = Some(moved);
    Ok(Reply::Return(code))
}

/// gdi32 の ExcludeClipRect: clip から矩形を抜く。
///
/// 実機で測った規則 (kikizake GDI.CLIP.EXRESULT): 残りが単一矩形でも COMPLEXREGION を返す。
///
/// # 契約
/// - 拒む: DC でない (NULL 以外)、画面の DC、面の大きさが分からなければ `End`
/// - 後: clip (無ければ面の全体) から矩形を抜いて、空なら NULLREGION、他は COMPLEXREGION。NULL の DC は 0
/// - 変える: ctx
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdi>, (u32, u32, u32, u32, u32)) -> Result<Reply, End>)]
pub(in crate::win::gdi32) fn exclude_clip_rect(ctx: &mut Ctx<'_, '_, Gdi>, (dc, left, top, right, bottom): (u32, u32, u32, u32, u32)) -> Result<Reply, End> {
    const API: &str = "ExcludeClipRect";
    if dc == 0 {
        return Ok(Reply::Return(0));
    }
    let current = dc_ref_of(ctx.dll(), API, dc)?;
    let rect = clip_rect(current, [left, top, right, bottom].map(u32::cast_signed));
    // 抜くのは clip そのもの。面で切るのは表示や照会のときだけ。
    let region = match &current.clip {
        Some(clip) => combine_scanline(clip.areas(), &[rect], Mode::Diff),
        None => combine_scanline(&[surface_bounds(ctx, API, current)?], &[rect], Mode::Diff),
    };
    let code = if region.is_empty() { NULLREGION } else { COMPLEXREGION };
    ctx.dll_mut().dc_state_mut(Hgdi(dc)).ok_or(state("DC が無い"))?.clip = Some(region);
    Ok(Reply::Return(code))
}

/// gdi32 の GetClipBox: clip の領域と面の全体の重なりを囲む矩形を返す (実機で測った規則)。
///
/// # 契約
/// - 拒む: DC でない (NULL 以外)、書けない RECT なら `End`
/// - 後: 重なりが空なら NULLREGION (1) で矩形は 0、1 つの矩形なら SIMPLEREGION (2)、他は COMPLEXREGION (3) で、矩形は論理座標。NULL の DC は 0 @test(sake::guests bufpaint::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — RECT を書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdi>, (u32, u32)) -> Result<Reply, End>)]
pub(in crate::win::gdi32) fn get_clip_box(ctx: &mut Ctx<'_, '_, Gdi>, (dc, rect): (u32, u32)) -> Result<Reply, End> {
    const API: &str = "GetClipBox";
    if dc == 0 {
        return Ok(Reply::Return(0));
    }
    // clip の領域 (無ければ面の全体) と面の全体の重なり。
    let (_, bounds, region) = visible(ctx, API, dc)?;
    let code = if region.areas().len() > 1 { complexity(&clip_to_rect(&region, bounds)) } else { complexity(&region) };
    // 答えは論理座標 (ウィンドウの原点が (3, 2) のメモリ DC で測った。Windows 実機 guest/bufpaint.golden の clipbox)。
    let (dx, dy) = ctx.dll().dc_ref(Hgdi(dc)).ok_or(state("DC が無い"))?.device(0, 0);
    let area = region.bounds().map_or(Area { left: 0, top: 0, right: 0, bottom: 0 }, |area| area.shift(dx.saturating_neg(), dy.saturating_neg()));
    let mut bytes = Vec::new();
    for v in [area.left, area.top, area.right, area.bottom] {
        bytes.extend_from_slice(&i32::try_from(v).unwrap_or(0).to_le_bytes());
    }
    abi::write_bytes(ctx.core().process, ctx.env(), Va::new(rect), &bytes).or_unsupported(API, Gdi32Case::UnwritableRect)?;
    Ok(Reply::Return(code))
}

/// # 契約
/// - 拒む: DC・領域のハンドルが不正、面の大きさが分からなければ `End`
/// - 後: DC の clip を領域の写しにして面との重なりの複雑さを返す。NULL は clip を外して SIMPLEREGION
/// - 変える: ctx
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdi>, (u32, u32)) -> Result<Reply, End>)]
pub(in crate::win::gdi32) fn select_clip_rgn(ctx: &mut Ctx<'_, '_, Gdi>, (dc, region): (u32, u32)) -> Result<Reply, End> {
    select_clip(ctx, "SelectClipRgn", dc, region, Mode::Copy)
}

/// # 契約
/// - 拒む: DC・領域のハンドルが不正、面の大きさが分からなければ `End`
/// - 後: clip と領域をモードで組み合わせ、面との重なりの複雑さを返す。NULL は COPY だけ clip を外し、他のモードや不正なモードは 0
/// - 変える: ctx
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdi>, (u32, u32, u32)) -> Result<Reply, End>)]
pub(in crate::win::gdi32) fn ext_select_clip_rgn(ctx: &mut Ctx<'_, '_, Gdi>, (dc, region, mode): (u32, u32, u32)) -> Result<Reply, End> {
    let Some(mode) = Mode::of(mode) else { return Ok(Reply::Return(0)) };
    select_clip(ctx, "ExtSelectClipRgn", dc, region, mode)
}

/// # 契約
/// - 拒む: DC・領域のハンドルが不正、面の大きさが分からなければ `End`
/// - 後: 領域の写しを使って clip を更新する。初回の OR・XOR・DIFF は面全体との演算
/// - 変える: ctx
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: 番地や語はどの値でも (ゲストのメモリを読み書きするだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdi>, &str, u32, u32, Mode) -> Result<Reply, End>)]
pub(super) fn select_clip(ctx: &mut Ctx<'_, '_, Gdi>, api: &'static str, dc: u32, region: u32, mode: Mode) -> Result<Reply, End> {
    let current = dc_ref_of(ctx.dll(), api, dc)?;
    if region == 0 {
        if mode != Mode::Copy {
            return Ok(Reply::Return(0));
        }
        ctx.dll_mut().dc_state_mut(Hgdi(dc)).ok_or(state("DC が無い"))?.clip = None;
        return Ok(Reply::Return(SIMPLEREGION));
    }
    let rgn = ctx.dll().region(Hgdi(region)).ok_or(unsupported(api, Gdi32Case::NotRegion))?;
    let bounds = surface_bounds(ctx, api, current)?;
    let clip = match (&current.clip, mode) {
        (_, Mode::Copy) | (None, Mode::And) => rgn.clone(),
        (None, _) => combine_scanline(&[bounds], rgn.areas(), mode),
        (Some(old), _) => combine_scanline(old.areas(), rgn.areas(), mode),
    };
    // GetClipRgn と OffsetClipRgn は面の外も使う。戻り値だけ面との重なりで測る。
    let code = complexity(&clip_to_rect(&clip, bounds));
    ctx.dll_mut().dc_state_mut(Hgdi(dc)).ok_or(state("DC が無い"))?.clip = Some(clip);
    Ok(Reply::Return(code))
}

/// # 契約
/// - 拒む: DC でない、領域でないハンドルなら `End`
/// - 後: clip を領域に写して 1。clip が無ければ 0 で領域は変えない。NULL なら 0
/// - 変える: ctx
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdi>, (u32, u32)) -> Result<Reply, End>)]
pub(in crate::win::gdi32) fn get_clip_rgn(ctx: &mut Ctx<'_, '_, Gdi>, (dc, region): (u32, u32)) -> Result<Reply, End> {
    const API: &str = "GetClipRgn";
    use crate::win::gdi32::Object;
    let current = dc_ref_of(ctx.dll(), API, dc)?;
    if region == 0 {
        return Ok(Reply::Return(0));
    }
    let clip = match &current.clip {
        None => return Ok(Reply::Return(0)),
        Some(clip) => clip.clone(),
    };
    match ctx.dll_mut().get_mut(Hgdi(region)) {
        Some(Object::Region(into)) => *into = clip,
        _ => return Err(unsupported(API, Gdi32Case::NotRegion)),
    }
    Ok(Reply::Return(1))
}

/// # 契約
/// - 拒む: なし
/// - 後: 待つものが無いので TRUE
/// - 変える: なし
pub(in crate::win::gdi32) const fn gdi_flush(_: &mut Ctx<'_, '_, Gdi>, (): ()) -> Result<Reply, End> {
    // 描画は関数の中で DIB のメモリへ書き終えているので、待つものは無い。
    Ok(Reply::Return(TRUE))
}

/// クラスのブラシ (WNDCLASS の hbrBackground の 0 でない値)。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum ClassBrush {
    /// ブラシのハンドル。
    Handle(u32),
    /// システムの色の番号 + 1 の表す色。
    Color(Rgb),
}

/// DefWindowProcA の WM_ERASEBKGND: クラスのブラシ `brush` で、DC `dc` のクライアントの全体 (`width` × `height`、論理の
/// 座標の左上から) を塗る (PATCOPY。FillRect と同じ)。
///
/// # 契約
/// - 拒む: DC でない、ブラシでないハンドル、`fill` の拒むものは `End`
/// - 後: クライアントの全体を装置の座標にし、DC の切り抜きの内をブラシで PATCOPY する @test(sake::guests showframed::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — `fill` に従う
///
/// 篩型で絞らない: 番地や語はどの値でも (ゲストのメモリを読み書きするだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdi>, u32, ClassBrush, i32, i32) -> Result<(), End>)]
pub(crate) fn erase_background(ctx: &mut Ctx<'_, '_, Gdi>, dc: u32, brush: ClassBrush, width: i32, height: i32) -> Result<(), End> {
    const API: &str = "DefWindowProcA";
    let target = draw_target(ctx, API, dc)?;
    let brush = match brush {
        ClassBrush::Handle(brush) => ctx.dll().brush_on(&target.dc, Hgdi(brush)),
        ClassBrush::Color(color) => Some(Brush::Solid(ColorRef::of(color))),
    }
    .ok_or(unsupported(API, Gdi32Case::ClassBrushNotBrush))?;
    let (x0, y0) = target.dc.device(0, 0);
    let (x1, y1) = target.dc.device(width, height);
    fill(ctx, API, &target, Area { left: x0, top: y0, right: x1, bottom: y1 }, brush, PATCOPY)
}
