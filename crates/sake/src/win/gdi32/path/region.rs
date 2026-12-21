//! パスと領域 — PathToRegion・SelectClipPath・マイタの限界。

use super::{closed_path, figures_scaled};
use crate::end::End;
use crate::guest::Va;
use crate::win::Reply;
use crate::win::api::{FALSE, TRUE};
use crate::win::ctx::Ctx;
use crate::win::gdi32::regions::{Mode, combine_scanline};
use crate::win::gdi32::surface::Region;
use crate::win::gdi32::{Gdi, Hgdi};

/// # 契約
/// - 拒む: なし
/// - 後: パスの領域で clip をモードどおりに組み合わせて TRUE。閉じたパスや領域が無ければ FALSE。成功ならパスは消費される (gdipath.golden selclip.after)
/// - 変える: ctx
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdi>, (u32, u32)) -> Result<Reply, End>)]
pub(super) fn select_clip_path(ctx: &mut Ctx<'_, '_, Gdi>, (dc, mode): (u32, u32)) -> Result<Reply, End> {
    const API: &str = "SelectClipPath";
    if closed_path(ctx, dc).is_none() {
        return Ok(Reply::Return(FALSE));
    }
    let Some(rgn) = region_of_path(ctx, dc) else {
        return Ok(Reply::Return(FALSE));
    };
    let Some(mode) = Mode::of(mode) else {
        return Ok(Reply::Return(FALSE));
    };
    // clip が無いときの XOR・DIFF は面の全体から引く — 暗黙の clip は面の大きさ
    // (kikizake path clip-4/6/7: 弧の形が抜けた複雑な領域になり clipbox は 3)
    let consume = |ctx: &mut Ctx<'_, '_, Gdi>| {
        if let Some(state) = ctx.dll_mut().dc_state_mut(Hgdi(dc)) {
            state.path = None;
        }
    };
    let has_clip = ctx.dll().dc_ref(Hgdi(dc)).is_some_and(|state| state.clip.is_some());
    let combined = match (has_clip, mode) {
        (false, Mode::Copy | Mode::And) | (true, Mode::Copy) => rgn,
        (false, _) => {
            // 暗黙の clip は面の大きさ — 面が分からなければ領域を据えずに成功 (パスだけ消費)
            let Some(current) = ctx.dll().dc_ref(Hgdi(dc)) else {
                consume(ctx);
                return Ok(Reply::Return(TRUE));
            };
            let Ok(bounds) = crate::win::gdi32::draw::surface_bounds(ctx, API, current) else {
                consume(ctx);
                return Ok(Reply::Return(TRUE));
            };
            combine_scanline(&[bounds], rgn.areas(), mode)
        }
        (true, _) => {
            let clip = ctx.dll().dc_ref(Hgdi(dc)).and_then(|state| state.clip.clone()).unwrap_or_else(|| combine_scanline(&[], &[], Mode::Or));
            combine_scanline(clip.areas(), rgn.areas(), mode)
        }
    };
    if let Some(state) = ctx.dll_mut().dc_state_mut(Hgdi(dc)) {
        state.clip = Some(combined);
        state.path = None;
    }
    Ok(Reply::Return(TRUE))
}

/// # 契約
/// - 拒む: 領域を表に入れられなければ `End`
/// - 後: パスの領域のハンドルを返してパスを消費する。閉じたパスが無ければ 0
/// - 変える: ctx
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdi>, (u32,)) -> Result<Reply, End>)]
pub(super) fn path_to_region(ctx: &mut Ctx<'_, '_, Gdi>, (dc,): (u32,)) -> Result<Reply, End> {
    const API: &str = "PathToRegion";
    if closed_path(ctx, dc).is_none_or(|path| path.points.is_empty()) {
        // 空のパスは領域を作らず 0 — それでもパスは消費される (order-3)
        if let Some(state) = ctx.dll_mut().dc_state_mut(Hgdi(dc)) {
            state.path = None;
        }
        return Ok(Reply::Return(0));
    }
    let Some(region) = region_of_path(ctx, dc) else {
        return Ok(Reply::Return(0));
    };
    let handle = crate::win::gdi32::regions::insert_region(ctx, API, region)?;
    // 成功ならパスは消費される (gdipath.golden pathrgn.after)
    if let Some(state) = ctx.dll_mut().dc_state_mut(Hgdi(dc)) {
        state.path = None;
    }
    Ok(Reply::Return(handle))
}

/// 速い充填の図形か — 1 図形で 40 点以下、y の向きが上がって下がる転回を 2 回までしか
/// しない (GDI.RGN.LOOSE — kikizake のモデル)。転回のない図形は領域の下端が緩まない。
///
/// # 契約
/// - 前: `figures` は 28.4 の頂点列
/// - 拒む: 失敗しない
/// - 後: 速い充填なら true
#[flux_rs::spec(fn(&[Vec<(i64, i64)>]) -> bool)]
fn fast_fill_figures(figures: &[Vec<(i64, i64)>]) -> bool {
    let [p] = figures else { return false };
    if p.len() > 40 {
        return false;
    }
    let ys: Vec<i64> = p.iter().map(|q| q.1).collect();
    let n = ys.len();
    if n == 0 {
        return true;
    }
    // y の増減の符号の列 (水平は除く)
    let mut d: Vec<bool> = Vec::new();
    for i in 0..n {
        let (a, b) = (ys.get(i).copied().unwrap_or(0), ys.get(i.wrapping_add(1).checked_rem(n).unwrap_or(0)).copied().unwrap_or(0));
        if a != b {
            d.push(b > a);
        }
    }
    if d.is_empty() {
        return true;
    }
    let mut turns = 0usize;
    for i in 0..d.len() {
        if d.get(i).copied().unwrap_or(false) != d.get(i.wrapping_add(1).checked_rem(d.len()).unwrap_or(0)).copied().unwrap_or(false) {
            turns = turns.saturating_add(1);
        }
    }
    turns <= 2
}

/// パスから領域を組み立てる — 図は暗に閉じ、ベジェは展開し、塗りの規則で走査する。
///
/// # 契約
/// - 拒む: 失敗しない
/// - 後: パスの領域。閉じたパスが無ければ None
///
/// 篩型で絞らない: 番号はどの値でも (表を引くだけ)
#[flux_rs::spec(fn(&Ctx<Gdi>, u32) -> Option<Region>)]
pub(super) fn region_of_path(ctx: &Ctx<'_, '_, Gdi>, dc: u32) -> Option<Region> {
    let winding = ctx.dll().dc_ref(Hgdi(dc)).is_some_and(|state| state.attributes.polyfill == 2);
    let points = &closed_path(ctx, dc)?.points;
    let figures = figures_scaled(points);
    use crate::win::gdi32::regions::{polygon_rows_integer_pub, polygon_rows_scaled_pub};
    let mut region: Region = combine_scanline(&[], &[], Mode::Or);
    let mut ymax = i64::MIN;
    // 頂点が全部整数の画素なら整数の走査 (X11 式 Bresenham) — 図は一緒に走査する
    // (kikizake rgn.rs: 厳密な有理数の交差とは別の規則。curve-120 群の sliver で確定)
    let whole = figures.iter().all(|f| f.iter().all(|v| v.0 % 16 == 0 && v.1 % 16 == 0));
    if whole {
        let mut intfigs: Vec<Vec<(i64, i64)>> = Vec::new();
        for f in &figures {
            let mut inner: Vec<(i64, i64)> = Vec::new();
            for v in f {
                inner.push((v.0 / 16, v.1 / 16));
            }
            intfigs.push(inner);
        }
        for verts in &figures {
            ymax = ymax.max(verts.iter().map(|v| v.1).max().unwrap_or(0));
        }
        let rows = polygon_rows_integer_pub(&intfigs, winding);
        region = combine_scanline(&rows, &[], Mode::Or);
    } else {
        for verts in &figures {
            if verts.len() < 2 {
                continue;
            }
            ymax = ymax.max(verts.iter().map(|v| v.1).max().unwrap_or(0));
            let rows = polygon_rows_scaled_pub(verts, winding, 4);
            let piece = combine_scanline(&rows, &[], Mode::Or);
            region = combine_scanline(region.areas(), piece.areas(), Mode::Or);
        }
    }
    if ymax > i64::MIN {
        // 下端は頂点の最大の切り上げまで緩むことがある — ただし速い充填の図形
        // (1 図形で 40 点以下・y の向きの転回が 2 回まで) では緩まない
        // (kikizake path loose-41・curve-76/80 と rgn のモデル — GDI.RGN.LOOSE)
        let bottom = crate::win::division::ceil_div(ymax, 16);
        if !fast_fill_figures(&figures) {
            region = region.with_extended_bottom(bottom);
        }
    }
    Some(region)
}

/// # 契約
/// - 拒む: 書けなければ `End`
/// - 後: 限界を据えて TRUE。old が NULL でなければ前の値を書く。DC が NULL、限界が 1.0 未満なら FALSE
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdi>, (u32, u32, u32)) -> Result<Reply, End>)]
pub(super) fn set_miter_limit(ctx: &mut Ctx<'_, '_, Gdi>, (dc, limit, old): (u32, u32, u32)) -> Result<Reply, End> {
    if f32::from_bits(limit) < 1.0 {
        // 限界は 1.0 未満を拒む — 前の値は書かれない (miter ケース)
        return Ok(Reply::Return(FALSE));
    }
    let Some(state) = ctx.dll_mut().dc_state_mut(Hgdi(dc)) else {
        return Ok(Reply::Return(FALSE));
    };
    let previous = state.miter_limit;
    state.miter_limit = limit;
    if old != 0 {
        let bits = previous.to_le_bytes();
        return Ok(ctx.write_or_raise(Va::new(old), &bits)?.err().unwrap_or(Reply::Return(TRUE)));
    }
    Ok(Reply::Return(TRUE))
}

/// # 契約
/// - 拒む: 書けなければ `End`
/// - 後: 限界を書いて TRUE。DC が NULL、out が NULL なら FALSE
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdi>, (u32, u32)) -> Result<Reply, End>)]
pub(super) fn get_miter_limit(ctx: &mut Ctx<'_, '_, Gdi>, (dc, out): (u32, u32)) -> Result<Reply, End> {
    let Some(state) = ctx.dll().dc_ref(Hgdi(dc)) else {
        return Ok(Reply::Return(FALSE));
    };
    if out == 0 {
        return Ok(Reply::Return(FALSE));
    }
    let bits = state.miter_limit.to_le_bytes();
    Ok(ctx.write_or_raise(Va::new(out), &bits)?.err().unwrap_or(Reply::Return(TRUE)))
}
