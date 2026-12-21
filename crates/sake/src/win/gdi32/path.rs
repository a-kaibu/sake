//! パス — BeginPath から EndPath の間の描画を装置の座標で記録し、問い合わせ・塗り・輪郭・領域に使う。
//! 実機で測った規則 (kikizake path の order 家族): 記録の途中では GetPath は -1、描画系は失敗する。
//! AbortPath はいつでも TRUE で記録も閉じたパスも捨てる。

use sake_cpu::integer::{saturating_i32_from_i64, saturating_i32_from_usize};

use super::pathflat::hfd32_flatten;
use super::{DcState, Hgdi};
use crate::end::End;
use crate::guest::Va;
use crate::win::api::{Api, FALSE, TRUE, api};
use crate::win::Reply;
use crate::win::ctx::Ctx;
use crate::win::gdi32::Gdi;

mod region;
mod render;

use region::{get_miter_limit, path_to_region, select_clip_path, set_miter_limit};
use render::{fill_path, stroke_and_fill_path, stroke_path};

/// パスの点の種類 (wingdi.h の値そのまま) — 図を閉じる印。
pub const PT_CLOSEFIGURE: u8 = 1;
/// 線。
pub const PT_LINETO: u8 = 2;
/// ベジェ。
pub const PT_BEZIERTO: u8 = 4;
/// 図の先頭。
pub const PT_MOVETO: u8 = 6;

/// 記録したパス — 連続の装置の座標の点と種類の列 (GetPath が逆変換して一度だけ丸める)。
#[derive(Clone, Debug)]
pub struct PathData {
    // 比較はビット単位 — クローンの同一性のためで浮動小数点の意味論は要らない
    /// 点の列 (連続の装置の座標と種類)。
    pub points: Vec<(f64, f64, u8)>,
    /// 記録の途中か (BeginPath から EndPath/AbortPath まで)。
    pub recording: bool,
    /// まだ図に入っていない move — move は線や図形が錨になるまで記録に出ない
    /// (gdipath.golden: begin.again.count — move だけのパスは空)。
    pub pending_move: Option<(f64, f64)>,
}

impl PartialEq for PathData {
    /// ビット単位の比較 — クローンの同一性を確かめるためで、浮動小数点の意味論は要らない。
    #[flux_rs::spec(fn(&Self, &Self) -> bool)]
    fn eq(&self, other: &Self) -> bool {
        let bits = |p: &[(f64, f64, u8)]| -> Vec<(u64, u64, u8)> { p.iter().map(|&(x, y, k)| (x.to_bits(), y.to_bits(), k)).collect() };
        self.recording == other.recording
            && bits(&self.points) == bits(&other.points)
            && self.pending_move.map(|(x, y)| (x.to_bits(), y.to_bits())) == other.pending_move.map(|(x, y)| (x.to_bits(), y.to_bits()))
    }
}

impl Eq for PathData {}

/// パスの関数。
pub static APIS: [Api; 14] = [
    api!(Gdi32, "BeginPath", begin_path),
    api!(Gdi32, "EndPath", end_path),
    api!(Gdi32, "AbortPath", abort_path),
    api!(Gdi32, "CloseFigure", close_figure),
    api!(Gdi32, "GetPath", get_path),
    api!(Gdi32, "FlattenPath", flatten_path),
    api!(Gdi32, "WidenPath", widen_path),
    api!(Gdi32, "FillPath", fill_path),
    api!(Gdi32, "StrokePath", stroke_path),
    api!(Gdi32, "StrokeAndFillPath", stroke_and_fill_path),
    api!(Gdi32, "SelectClipPath", select_clip_path),
    api!(Gdi32, "PathToRegion", path_to_region),
    api!(Gdi32, "SetMiterLimit", set_miter_limit),
    api!(Gdi32, "GetMiterLimit", get_miter_limit),
];

/// 記録の途中なら点を足す — 描画の関数の先頭で呼ぶ。記録したら `true` (描画はしない)。
///
/// # 契約
/// - 前: x, y は論理の座標
/// - 拒む: 失敗しない
/// - 後: 記録の途中なら点を足して true。記録していなければ何もせず false
/// - 変える: ctx
///
/// 篩型で絞らない: 整数はどの値でも (印や座標として記録するだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdi>, u32, i32, i32, u8) -> bool)]
pub(crate) fn record_point(ctx: &mut Ctx<'_, '_, Gdi>, dc: u32, x: i32, y: i32, kind: u8) -> bool {
    if ctx.dll().dc_ref(Hgdi(dc)).is_none_or(|state| state.path.as_ref().is_none_or(|path| !path.recording)) {
        return false;
    }
    let (dx, dy) = super::pathrec::transform_input(ctx, dc, x, y);
    let Some(state) = ctx.dll_mut().dc_state_mut(Hgdi(dc)) else {
        return false;
    };
    record_device_point(state, dx, dy, kind);
    true
}

/// 装置の座標の点の記録 — move は留め置き、他の点の前で流す (gdipath.golden begin.again.count:
/// move だけのパスは空)。
///
/// # 契約
/// - 前: dx, dy は装置の座標
/// - 拒む: 失敗しない
/// - 後: move なら留め置く。他なら留め置いた move を先に流してから点を足す
/// - 変える: state
///
/// 篩型で絞らない: 整数はどの値でも (算術するだけ)
#[flux_rs::spec(fn(&mut DcState, f64, f64, u8))]
pub(crate) fn record_device_point(state: &mut DcState, dx: f64, dy: f64, kind: u8) {
    let Some(path) = state.path.as_mut() else {
        return;
    };
    if kind & 6 == PT_MOVETO {
        path.pending_move = Some((dx, dy));
        return;
    }
    if let Some((mx, my)) = path.pending_move.take() {
        path.points.push((mx, my, PT_MOVETO));
    }
    path.points.push((dx, dy, kind));
}

/// 記録の途中か。
///
/// # 契約
/// - 拒む: 失敗しない
/// - 後: 記録の途中なら true
///
/// 篩型で絞らない: 番号はどの値でも (表を引くだけ)
#[flux_rs::spec(fn(&Ctx<Gdi>, u32) -> bool)]
pub(crate) fn is_recording(ctx: &Ctx<'_, '_, Gdi>, dc: u32) -> bool {
    ctx.dll().dc_ref(Hgdi(dc)).is_some_and(|state| state.path.as_ref().is_some_and(|path| path.recording))
}

/// 閉じたパス (記録の途中でないもの) — 無ければ `None`。
///
/// # 契約
/// - 拒む: 失敗しない
/// - 後: 閉じたパス (記録の途中でないもの) があればそれ、無ければ None
///
/// 篩型で絞らない: 番号はどの値でも (表を引くだけ)
#[flux_rs::spec(fn(&Ctx<Gdi>, u32) -> Option<&PathData>)]
pub(super) fn closed_path<'c>(ctx: &'c Ctx<'_, '_, Gdi>, dc: u32) -> Option<&'c PathData> {
    ctx.dll().dc_ref(Hgdi(dc))?.path.as_ref().filter(|path| !path.recording)
}

/// パスを捨てる — 描画系の関数はパスを消費する (kikizake path draw-0: strokepath の後 getpath は -1)。
///
/// # 契約
/// - 拒む: 失敗しない
/// - 後: パスを捨てる
/// - 変える: ctx
///
/// 篩型で絞らない: 番号はどの値でも (表を引くだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdi>, u32))]
pub(super) fn discard_path(ctx: &mut Ctx<'_, '_, Gdi>, dc: u32) {
    if let Some(state) = ctx.dll_mut().dc_state_mut(Hgdi(dc)) {
        state.path = None;
    }
}

/// # 契約
/// - 拒む: なし
/// - 後: 記録を始めて TRUE (途中なら前の記録を捨ててやり直し)。DC が NULL なら FALSE
/// - 変える: ctx
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdi>, (u32,)) -> Result<Reply, End>)]
fn begin_path(ctx: &mut Ctx<'_, '_, Gdi>, (dc,): (u32,)) -> Result<Reply, End> {
    if dc == 0 {
        return Ok(Reply::Return(FALSE));
    }
    let Some(state) = ctx.dll_mut().dc_state_mut(Hgdi(dc)) else {
        return Ok(Reply::Return(FALSE));
    };
    // 記録の途中でも TRUE — やり直すと前の記録は捨てる (gdipath.golden rec.begin.again)
    state.path = Some(PathData { points: Vec::new(), recording: true, pending_move: None });
    Ok(Reply::Return(TRUE))
}

/// 記録の途中のパスを可変で借りる — EndPath・CloseFigure・FlattenPath の共通の入口。
///
/// # 契約
/// - 拒む: 失敗しない
/// - 後: DC があって記録の途中ならパス。他は `None`
/// - 変える: ctx
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: 番号や語はどの値でも (表を引くだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdi>, u32) -> Option<&mut PathData>)]
fn recording_path_mut<'c>(ctx: &'c mut Ctx<'_, '_, Gdi>, dc: u32) -> Option<&'c mut PathData> {
    let state = ctx.dll_mut().dc_state_mut(Hgdi(dc))?;
    state.path.as_mut().filter(|path| path.recording)
}

/// 閉じたパス (記録の途中でないもの) を可変で借りる — FlattenPath の入口。
///
/// # 契約
/// - 拒む: 失敗しない
/// - 後: DC があって記録の途中でなければパス。他は `None`
/// - 変える: ctx
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: 番号はどの値でも (表を引くだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdi>, u32) -> Option<&mut PathData>)]
fn closed_path_mut<'c>(ctx: &'c mut Ctx<'_, '_, Gdi>, dc: u32) -> Option<&'c mut PathData> {
    let state = ctx.dll_mut().dc_state_mut(Hgdi(dc))?;
    state.path.as_mut().filter(|path| !path.recording)
}

/// # 契約
/// - 拒む: なし
/// - 後: 記録を閉じて TRUE。記録の途中でなければ FALSE
/// - 変える: ctx
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdi>, (u32,)) -> Result<Reply, End>)]
fn end_path(ctx: &mut Ctx<'_, '_, Gdi>, (dc,): (u32,)) -> Result<Reply, End> {
    let Some(path) = recording_path_mut(ctx, dc) else {
        return Ok(Reply::Return(FALSE));
    };
    path.recording = false;
    Ok(Reply::Return(TRUE))
}

/// # 契約
/// - 拒む: なし
/// - 後: パスを捨てて TRUE (無くても TRUE — kikizake path order-0)
/// - 変える: ctx
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdi>, (u32,)) -> Result<Reply, End>)]
fn abort_path(ctx: &mut Ctx<'_, '_, Gdi>, (dc,): (u32,)) -> Result<Reply, End> {
    if let Some(state) = ctx.dll_mut().dc_state_mut(Hgdi(dc)) {
        state.path = None;
    }
    Ok(Reply::Return(TRUE))
}

/// # 契約
/// - 拒む: なし
/// - 後: 今の図を閉じて TRUE。記録の途中でなければ FALSE
/// - 変える: ctx
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdi>, (u32,)) -> Result<Reply, End>)]
fn close_figure(ctx: &mut Ctx<'_, '_, Gdi>, (dc,): (u32,)) -> Result<Reply, End> {
    let Some(path) = recording_path_mut(ctx, dc) else {
        return Ok(Reply::Return(FALSE));
    };
    // 空のパスや図の無い状態でも TRUE を返す (order-4 — 実機は記録の途中なら常に成功)
    if path.points.is_empty() {
        return Ok(Reply::Return(TRUE));
    }
    let last = path.points.len().wrapping_sub(1);
    let (_, _, kind) = path.points.get(last).copied().unwrap_or((0.0, 0.0, 0));
    if kind & (PT_LINETO | PT_BEZIERTO) != 0
        && let Some(point) = path.points.get_mut(last)
    {
        point.2 |= PT_CLOSEFIGURE;
    }
    Ok(Reply::Return(TRUE))
}

/// # 契約
/// - 拒む: 書けない番地なら `Reply::Raise` (実機は access violation)
/// - 後: 点の数を返す。閉じたパスが無ければ -1。点と種類を書いて数を返す
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdi>, (u32, u32, u32, u32)) -> Result<Reply, End>)]
fn get_path(ctx: &mut Ctx<'_, '_, Gdi>, (dc, points, types, count): (u32, u32, u32, u32)) -> Result<Reply, End> {
    let fail = (-1i32).cast_unsigned();
    let Some(path) = closed_path(ctx, dc) else {
        return Ok(Reply::Return(fail));
    };
    let have = path.points.len();
    if count.cast_signed() == 0 {
        return Ok(Reply::Return(saturating_i32_from_usize(have).cast_unsigned()));
    }
    let want = crate::guest::host_len(count.cast_signed().max(0).cast_unsigned());
    if want < have {
        return Ok(Reply::Return(fail));
    }
    let mut pts = Vec::with_capacity(have.wrapping_mul(8));
    let mut tys = Vec::with_capacity(have);
    // 連続の装置の座標を逆変換して論理に戻し、半は上で一度だけ丸める
    // (kikizake path ellipsebig: 16 対 1 の写像で記録した点は 16 倍のスケールで出る)
    let round = |v: f64| -> i32 { saturating_i32_from_i64(super::xform::round_half_up(v)) };
    let mut out_pts: Vec<(i32, i32, u8)> = Vec::with_capacity(have);
    for &(x, y, kind) in &path.points {
        let (lx, ly) = super::pathrec::untransform(ctx, dc, x, y);
        out_pts.push((round(lx), round(ly), kind));
    }
    for (x, y, kind) in &out_pts {
        pts.extend_from_slice(&x.to_le_bytes());
        pts.extend_from_slice(&y.to_le_bytes());
        tys.push(*kind);
    }
    if points != 0
        && let Err(reply) = ctx.write_or_raise(Va::new(points), &pts)?
    {
        return Ok(reply);
    }
    if types != 0
        && let Err(reply) = ctx.write_or_raise(Va::new(types), &tys)?
    {
        return Ok(reply);
    }
    Ok(Reply::Return(saturating_i32_from_usize(have).cast_unsigned()))
}

/// # 契約
/// - 拒む: なし
/// - 後: パスが閉じていれば TRUE (ベジェを直線に展開する)。他は FALSE
/// - 変える: ctx
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdi>, (u32,)) -> Result<Reply, End>)]
fn flatten_path(ctx: &mut Ctx<'_, '_, Gdi>, (dc,): (u32,)) -> Result<Reply, End> {
    if closed_path(ctx, dc).is_none() {
        return Ok(Reply::Return(FALSE));
    }
    let Some(path) = closed_path_mut(ctx, dc) else {
        return Ok(Reply::Return(FALSE));
    };
    path.points = flatten_points(&path.points);
    Ok(Reply::Return(TRUE))
}

/// ベジェを de Casteljau の二分で直線に展開する — 連続のまま分ける (丸めは GetPath が一度だけ)。
/// 平らさの判定は深井戸 (arcflat)。
///
/// # 契約
/// - 拒む: 失敗しない
/// - 後: ベジェを直線に展開した点の列 (種類の閉じる印は保つ)
#[flux_rs::spec(fn(&[(f64, f64, u8)]) -> Vec<(f64, f64, u8)>)]
pub(super) fn flatten_points(points: &[(f64, f64, u8)]) -> Vec<(f64, f64, u8)> {
    let mut out: Vec<(f64, f64, u8)> = Vec::new();
    let mut i = 0usize;
    while i < points.len() {
        let (x, y, kind) = points.get(i).copied().unwrap_or((0.0, 0.0, 0));
        if kind & 6 == PT_BEZIERTO {
            // 3 つ一組 — 始点は前の点
            if i.wrapping_add(2) < points.len() {
                let (p1x, p1y, _) = points.get(i).copied().unwrap_or((0.0, 0.0, 0));
                let (p2x, p2y, _) = points.get(i.wrapping_add(1)).copied().unwrap_or((0.0, 0.0, 0));
                let (p3x, p3y, k3) = points.get(i.wrapping_add(2)).copied().unwrap_or((0.0, 0.0, 0));
                // 始点は out の最後 (または前の点)
                let (p0x, p0y) = out.last().copied().map_or((x, y), |(px, py, _)| (px, py));
                let close = k3 & PT_CLOSEFIGURE;
                flatten_bezier((p0x, p0y), (p1x, p1y), (p2x, p2y), (p3x, p3y), close, &mut out, 0);
                i = i.wrapping_add(3);
                continue;
            }
        }
        out.push((x, y, kind));
        i = i.wrapping_add(1);
    }
    out
}

/// ベジェを win32k の HFD32 で直線に展開する。座標が境界を外れるときだけ旧来の二分に退く。
///
/// # 契約
/// - 拒む: 失敗しない
/// - 後: 平らに展開した点を line として足す (種類の閉じる印は最後に保つ)
/// - 変える: out
///
/// 篩型で絞らない: 切れ端はどの長さでも、座標はどの値でも (算術するだけ)
#[flux_rs::spec(fn((f64, f64), (f64, f64), (f64, f64), (f64, f64), u8, &mut Vec<(f64, f64, u8)>, u32))]
fn flatten_bezier(p0: (f64, f64), p1: (f64, f64), p2: (f64, f64), p3: (f64, f64), close: u8, out: &mut Vec<(f64, f64, u8)>, depth: u32) {
    // 閉じる印は右の背骨の終点 (最後の葉) だけに着く — 集めてから最後に着ける
    let pts: Vec<(f64, f64)> = if let Some(pts) = hfd32_flatten([p0, p1, p2, p3]) {
        pts
    } else {
        // HFD32 の境界を外れたときの退避 — 実数の再帰で連続のまま分ける
        let mut pts = Vec::new();
        super::draw::subdivide_bezier_f64(p0, p1, p2, p3, depth, &mut |q| pts.push(q));
        pts
    };
    let n = pts.len();
    for (i, (x, y)) in pts.into_iter().enumerate() {
        let c = if i.wrapping_add(1) == n { close } else { 0 };
        out.push((x, y, PT_LINETO | c));
    }
}

/// # 契約
/// - 拒む: なし
/// - 後: パスが閉じていれば TRUE (輪郭の展開は実機未検証 — ペン掃引の輪郭構築は最深井戸)。他は FALSE
/// - 変える: なし
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdi>, (u32,)) -> Result<Reply, End>)]
fn widen_path(ctx: &mut Ctx<'_, '_, Gdi>, (dc,): (u32,)) -> Result<Reply, End> {
    if closed_path(ctx, dc).is_none() {
        return Ok(Reply::Return(FALSE));
    }
    Ok(Reply::Return(TRUE))
}
/// パスを 16 倍の固定小数点の図に分ける — 領域の走査用 (実機は POINTFIX のまま走査する)。
///
/// # 契約
/// - 拒む: 失敗しない
/// - 後: ベジェを直線に展開し、move で区切った図ごとの 16 倍の頂点の列
#[flux_rs::spec(fn(&[(f64, f64, u8)]) -> Vec<Vec<(i64, i64)>>)]
pub(super) fn figures_scaled(points: &[(f64, f64, u8)]) -> Vec<Vec<(i64, i64)>> {
    let flat = flatten_points(points);
    let scale = |v: f64| -> i64 { super::xform::round_half_up(v * 16.0) };
    let mut figures: Vec<Vec<(i64, i64)>> = Vec::new();
    for (x, y, kind) in flat {
        if kind & 6 == PT_MOVETO || figures.is_empty() {
            figures.push(Vec::new());
        }
        if let Some(figure) = figures.last_mut() { figure.push((scale(x), scale(y))); }
    }
    figures
}

/// 図ごとの閉じの印 — 図のどこかの点が CLOSEFIGURE を持てば true。
///
/// # 契約
/// - 拒む: 失敗しない
/// - 後: 図ごとの閉じの印
///
/// 篩型で絞らない: 番号はどの値でも (表を引くだけ)
#[flux_rs::spec(fn(&Ctx<Gdi>, u32) -> Vec<bool>)]
pub(super) fn close_flags(ctx: &Ctx<'_, '_, Gdi>, dc: u32) -> Vec<bool> {
    let mut flags: Vec<bool> = Vec::new();
    let mut cur = false;
    let points = match closed_path(ctx, dc) {
        Some(path) => path.points.as_slice(),
        None => &[],
    };
    for &(_, _, kind) in points {
        if kind & 6 == PT_MOVETO {
            flags.push(cur);
            cur = false;
        }
        if kind & PT_CLOSEFIGURE != 0 {
            cur = true;
        }
    }
    flags.push(cur);
    flags.into_iter().skip(1).collect()
}
