//! パス — BeginPath から EndPath の間の描画を装置の座標で記録し、問い合わせ・塗り・輪郭・領域に使う。
//! 実機で測った規則 (kikizake path の order 家族): 記録の途中では GetPath は -1、描画系は失敗する。
//! AbortPath はいつでも TRUE で記録も閉じたパスも捨てる。

use sake_cpu::integer::{saturating_i32_from_i64, saturating_i32_from_usize};

use super::api::write_guest;
use super::pathflat::hfd32_flatten;
use super::DcState;
use super::Hgdi;
use crate::end::End;
use crate::win::api::{At, FALSE, TRUE};
use crate::win::{Env, Reply, Windows};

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
    fn eq(&self, other: &Self) -> bool {
        let bits = |p: &[(f64, f64, u8)]| -> Vec<(u64, u64, u8)> { p.iter().map(|&(x, y, k)| (x.to_bits(), y.to_bits(), k)).collect() };
        self.recording == other.recording
            && bits(&self.points) == bits(&other.points)
            && self.pending_move.map(|(x, y)| (x.to_bits(), y.to_bits())) == other.pending_move.map(|(x, y)| (x.to_bits(), y.to_bits()))
    }
}

impl Eq for PathData {}

/// 記録の途中なら点を足す — 描画の関数の先頭で呼ぶ。記録したら `true` (描画はしない)。
/// # 契約
/// - 前: x, y は論理の座標
/// - 拒む: 失敗しない
/// - 後: 記録の途中なら点を足して true。記録していなければ何もせず false
/// - 変える: win.gdi
pub(super) fn record_point(win: &mut Windows, dc: u32, x: i32, y: i32, kind: u8) -> bool {
    if win.gdi.dc_ref(Hgdi(dc)).is_none_or(|state| state.path.as_ref().is_none_or(|path| !path.recording)) {
        return false;
    }
    let (dx, dy) = super::pathrec::transform_input(win, dc, x, y);
    let Some(state) = win.gdi.dc_state_mut(Hgdi(dc)) else {
        return false;
    };
    record_device_point(state, dx, dy, kind);
    true
}

/// 装置の座標の点の記録 — move は留め置き、他の点の前で流す (gdipath.golden begin.again.count:
/// move だけのパスは空)。
/// # 契約
/// - 前: dx, dy は装置の座標
/// - 拒む: 失敗しない
/// - 後: move なら留め置く。他なら留め置いた move を先に流してから点を足す
/// - 変える: state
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
/// # 契約
/// - 前: なし
/// - 拒む: 失敗しない
/// - 後: 記録の途中なら true
pub(super) fn is_recording(win: &Windows, dc: u32) -> bool {
    win.gdi.dc_ref(Hgdi(dc)).is_some_and(|state| state.path.as_ref().is_some_and(|path| path.recording))
}

/// 閉じたパス (記録の途中でないもの) — 無ければ `None`。
/// # 契約
/// - 前: なし
/// - 拒む: 失敗しない
/// - 後: 閉じたパス (記録の途中でないもの) があればそれ、無ければ None
fn closed_path(win: &Windows, dc: u32) -> Option<&PathData> {
    win.gdi.dc_ref(Hgdi(dc))?.path.as_ref().filter(|path| !path.recording)
}

/// # 契約
/// - 前: なし
/// - 拒む: なし
/// - 後: 記録を始めて TRUE (途中なら前の記録を捨ててやり直し)。DC が NULL なら FALSE
/// - 変える: win.gdi
/// - 失敗: 何も変えない
pub(super) fn begin_path(win: &mut Windows, _: &mut Env<'_>, _: At, [dc]: [u32; 1]) -> Result<Reply, End> {
    if dc == 0 {
        return Ok(Reply::Return(FALSE));
    }
    let Some(state) = win.gdi.dc_state_mut(Hgdi(dc)) else {
        return Ok(Reply::Return(FALSE));
    };
    // 記録の途中でも TRUE — やり直すと前の記録は捨てる (gdipath.golden rec.begin.again)
    state.path = Some(PathData { points: Vec::new(), recording: true, pending_move: None });
    Ok(Reply::Return(TRUE))
}

/// # 契約
/// - 前: なし
/// - 拒む: なし
/// - 後: 記録を閉じて TRUE。記録の途中でなければ FALSE
/// - 変える: win.gdi
/// - 失敗: 何も変えない
pub(super) fn end_path(win: &mut Windows, _: &mut Env<'_>, _: At, [dc]: [u32; 1]) -> Result<Reply, End> {
    let Some(state) = win.gdi.dc_state_mut(Hgdi(dc)) else {
        return Ok(Reply::Return(FALSE));
    };
    let Some(path) = state.path.as_mut() else {
        return Ok(Reply::Return(FALSE));
    };
    if !path.recording {
        return Ok(Reply::Return(FALSE));
    }
    path.recording = false;
    Ok(Reply::Return(TRUE))
}

/// # 契約
/// - 前: なし
/// - 拒む: なし
/// - 後: パスを捨てて TRUE (無くても TRUE — kikizake path order-0)
/// - 変える: win.gdi
/// - 失敗: 何も変えない
pub(super) fn abort_path(win: &mut Windows, _: &mut Env<'_>, _: At, [dc]: [u32; 1]) -> Result<Reply, End> {
    if let Some(state) = win.gdi.dc_state_mut(Hgdi(dc)) {
        state.path = None;
    }
    Ok(Reply::Return(TRUE))
}

/// # 契約
/// - 前: なし
/// - 拒む: なし
/// - 後: 今の図を閉じて TRUE。記録の途中でなければ FALSE
/// - 変える: win.gdi
/// - 失敗: 何も変えない
pub(super) fn close_figure(win: &mut Windows, _: &mut Env<'_>, _: At, [dc]: [u32; 1]) -> Result<Reply, End> {
    let Some(state) = win.gdi.dc_state_mut(Hgdi(dc)) else {
        return Ok(Reply::Return(FALSE));
    };
    let Some(path) = state.path.as_mut() else {
        return Ok(Reply::Return(FALSE));
    };
    if !path.recording {
        return Ok(Reply::Return(FALSE));
    }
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
/// - 前: なし
/// - 拒む: kome の失敗なら `End`
/// - 後: 点の数を返す。閉じたパスが無ければ -1。点と種類を書いて数を返す
/// - 変える: env, win
/// - 失敗: 変えうる env — 書く途中で止まる
pub(super) fn get_path(win: &mut Windows, env: &mut Env<'_>, _: At, [dc, points, types, count]: [u32; 4]) -> Result<Reply, End> {
    let fail = (-1i32).cast_unsigned();
    let Some(path) = closed_path(win, dc) else {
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
        let (lx, ly) = super::pathrec::untransform(win, dc, x, y);
        out_pts.push((round(lx), round(ly), kind));
    }
    for (x, y, kind) in &out_pts {
        pts.extend_from_slice(&x.to_le_bytes());
        pts.extend_from_slice(&y.to_le_bytes());
        tys.push(*kind);
    }
    if points != 0 && !write_guest(win, env, points, &pts)? {
        return Ok(Reply::Return(fail));
    }
    if types != 0 && !write_guest(win, env, types, &tys)? {
        return Ok(Reply::Return(fail));
    }
    Ok(Reply::Return(saturating_i32_from_usize(have).cast_unsigned()))
}

/// # 契約
/// - 前: なし
/// - 拒む: なし
/// - 後: パスが閉じていれば TRUE (ベジェの展開はまだ)。他は FALSE
/// - 変える: win.gdi
/// - 失敗: 何も変えない
pub(super) fn flatten_path(win: &mut Windows, _: &mut Env<'_>, _: At, [dc]: [u32; 1]) -> Result<Reply, End> {
    if closed_path(win, dc).is_none() {
        return Ok(Reply::Return(FALSE));
    }
    let Some(state) = win.gdi.dc_state_mut(Hgdi(dc)) else {
        return Ok(Reply::Return(FALSE));
    };
    let Some(path) = state.path.as_mut() else {
        return Ok(Reply::Return(FALSE));
    };
    path.points = flatten_points(&path.points);
    Ok(Reply::Return(TRUE))
}

/// ベジェを de Casteljau の二分で直線に展開する — 連続のまま分ける (丸めは GetPath が一度だけ)。
/// 平らさの判定は深井戸 (arcflat)。
/// # 契約
/// - 前: なし
/// - 拒む: 失敗しない
/// - 後: ベジェを直線に展開した点の列 (種類の閉じる印は保つ)
fn flatten_points(points: &[(f64, f64, u8)]) -> Vec<(f64, f64, u8)> {
    let mut out: Vec<(f64, f64, u8)> = Vec::new();
    let mut i = 0usize;
    while i < points.len() {
        let (x, y, kind) = points.get(i).copied().unwrap_or((0.0, 0.0, 0));
        if kind & 6 == PT_BEZIERTO {
            // 3 つ一組 — 始点は前の点
            if i.wrapping_add(2) < points.len().wrapping_add(1) && i.wrapping_add(2) < points.len() && i.is_multiple_of(1) {
                let (p1x, p1y, _) = points.get(i).copied().unwrap_or((0.0, 0.0, 0));
                let (p2x, p2y, _) = points.get(i.wrapping_add(1)).copied().unwrap_or((0.0, 0.0, 0));
                let (p3x, p3y, k3) = points.get(i.wrapping_add(2)).copied().unwrap_or((0.0, 0.0, 0));
                // 始点は out の最後 (または前の点)
                let (p0x, p0y) = out.last().copied().map(|(x, y, _)| (x, y)).unwrap_or((x, y));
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
/// # 契約
/// - 前: なし
/// - 拒む: 失敗しない
/// - 後: 平らに展開した点を line として足す (種類の閉じる印は最後に保つ)
/// - 変える: out
fn flatten_bezier(p0: (f64, f64), p1: (f64, f64), p2: (f64, f64), p3: (f64, f64), close: u8, out: &mut Vec<(f64, f64, u8)>, depth: u32) {
    if let Some(pts) = hfd32_flatten([p0, p1, p2, p3]) {
        let n = pts.len();
        for (i, (x, y)) in pts.into_iter().enumerate() {
            let c = if i.wrapping_add(1) == n { close } else { 0 };
            out.push((x, y, PT_LINETO | c));
        }
        return;
    }
    flatten_bezier_f(p0, p1, p2, p3, close, out, depth);
}

/// 実数の再帰の分割 — HFD32 の境界を外れたときの退避。連続のまま分ける。
/// # 契約
/// - 前: なし
/// - 拒む: 失敗しない
/// - 後: 平らなら終点を line で足し、そうでなければ半分に分けて再帰する
/// - 変える: out
fn flatten_bezier_f(p0: (f64, f64), p1: (f64, f64), p2: (f64, f64), p3: (f64, f64), close: u8, out: &mut Vec<(f64, f64, u8)>, depth: u32) {
    if bezier_flat_f(p0, p1, p2, p3) || depth >= 20 {
        out.push((p3.0, p3.1, PT_LINETO | close));
        return;
    }
    let mid = |a: (f64, f64), b: (f64, f64)| -> (f64, f64) { ((a.0 + b.0) / 2.0, (a.1 + b.1) / 2.0) };
    let m01 = mid(p0, p1);
    let m12 = mid(p1, p2);
    let m23 = mid(p2, p3);
    let m012 = mid(m01, m12);
    let m123 = mid(m12, m23);
    let m0123 = mid(m012, m123);
    flatten_bezier_f(p0, m01, m012, m0123, 0, out, depth.wrapping_add(1));
    flatten_bezier_f(m0123, m123, m23, p3, close, out, depth.wrapping_add(1));
}

/// 制御点の列の二次差分 — 曲率の代理。
/// # 契約
/// - 前: なし
/// - 拒む: 失敗しない
/// - 後: 二次差分の大きさの大きい方が 2/3 画素より小さければ true (kikizake path arcflat で fitting)
fn bezier_flat_f(p0: (f64, f64), p1: (f64, f64), p2: (f64, f64), p3: (f64, f64)) -> bool {
    let d1x = p0.0 - 2.0 * p1.0 + p2.0;
    let d1y = p0.1 - 2.0 * p1.1 + p2.1;
    let d2x = p1.0 - 2.0 * p2.0 + p3.0;
    let d2y = p1.1 - 2.0 * p2.1 + p3.1;
    let n1 = d1x * d1x + d1y * d1y;
    let n2 = d2x * d2x + d2y * d2y;
    // 2/3 の二乗と比べる (sqrt を避ける)
    n1.max(n2) < (2.0 / 3.0) * (2.0 / 3.0)
}

/// # 契約
/// - 前: なし
/// - 拒む: なし
/// - 後: パスが閉じていれば TRUE (輪郭の展開は実機未検証)。他は FALSE
/// - 変える: なし
/// - 失敗: 何も変えない
pub(super) fn widen_path(win: &mut Windows, _: &mut Env<'_>, _: At, [dc]: [u32; 1]) -> Result<Reply, End> {
    if closed_path(win, dc).is_none() {
        return Ok(Reply::Return(FALSE));
    }
    Ok(Reply::Return(TRUE))
}

/// パスを図ごとに分ける — moveto で区切り、ベジェは直線に展開する。閉じの印は最後の点に残る。
/// # 契約
/// - 前: なし
/// - 拒む: 失敗しない
/// - 後: ベジェを直線に展開し、move で区切った図ごとの頂点の列
fn figures_of(points: &[(f64, f64, u8)]) -> Vec<Vec<(i64, i64)>> {
    let flat = flatten_points(points);
    let round = |v: f64| -> i64 { super::xform::round_half_up(v) };
    let mut figures: Vec<Vec<(i64, i64)>> = Vec::new();
    for (x, y, kind) in flat {
        if kind & 6 == PT_MOVETO || figures.is_empty() {
            figures.push(Vec::new());
        }
        if let Some(figure) = figures.last_mut() { figure.push((round(x), round(y))); }
    }
    figures
}

/// パスを 16 倍の固定小数点の図に分ける — 領域の走査用 (実機は POINTFIX のまま走査する)。
/// # 契約
/// - 前: なし
/// - 拒む: 失敗しない
/// - 後: ベジェを直線に展開し、move で区切った図ごとの 16 倍の頂点の列
fn figures_scaled(points: &[(f64, f64, u8)]) -> Vec<Vec<(i64, i64)>> {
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

/// # 契約
/// - 前: なし
/// - 拒む: 帯を読み書きできなければ `End`
/// - 後: 図の線分をペンで引いてパスを消費し TRUE。閉じたパスが無ければ FALSE
/// - 変える: env, win
/// - 失敗: 変えうる env, win — 描く途中で止まる
pub(super) fn stroke_path(win: &mut Windows, env: &mut Env<'_>, _: At, [dc]: [u32; 1]) -> Result<Reply, End> {
    // 固定小数点のまま引く — 実機の StrokePath は主軸を整数の画素で進めて従軸を線形補間し
    // 半は上で丸める (draw-4-strokepath: 楕円の輪郭 20 画素で厳密一致)。整数に丸めてから引くと
    // 曲線の画素がずれる
    let figures = match closed_path(win, dc) {
        Some(path) => figures_scaled(&path.points),
        None => return Ok(Reply::Return(FALSE)),
    };
    let closed_flags = close_flags(win, dc);
    let target = super::draw::target(win, "StrokePath", dc)?;
    let color = super::draw::pen_color(win, "StrokePath", &target.pixels, &target.dc)?;
    for (figure, closed) in figures.iter().zip(closed_flags.iter().chain(std::iter::repeat(&false))) {
        for i in 0..figure.len().saturating_sub(1) {
            stroke_segment_fixed(win, env, &target, figure.get(i).copied().unwrap_or((0, 0)), figure.get(i.wrapping_add(1)).copied().unwrap_or((0, 0)), color)?;
        }
        if *closed && figure.len() >= 2 {
            let last = figure.get(figure.len().wrapping_sub(1)).copied().unwrap_or((0, 0));
            let first = figure.first().copied().unwrap_or((0, 0));
            if last != first {
                stroke_segment_fixed(win, env, &target, last, first, color)?;
            }
        }
    }
    discard_path(win, dc);
    Ok(Reply::Return(TRUE))
}

/// 床への除算 (負でも床)。
/// # 契約
/// - 前: `b > 0`
/// - 後: a/b の床
fn floor_div_fixed(a: i128, b: i128) -> i128 {
    let q = a.checked_div(b).unwrap_or(0);
    if a.checked_rem(b).unwrap_or(0) != 0 && (a < 0) != (b < 0) { q.wrapping_sub(1) } else { q }
}

/// 28.4 固定小数点の線分を画素にする — 主軸を整数の画素で進め、従軸は厳密な有理数の
/// 補間で半は下に丸める (ceil(v-0.5))。向きは線分に従い、終わりの端は排他。
/// kikizake path random-0 (整数の折れ線) と draw-4-strokepath (分数の楕円) の両方で厳密一致。
///
/// # 契約
/// - 前: 座標は装置の 16 倍
/// - 拒む: 画素を書けなければ `End`
/// - 後: 線分の画素をペンで塗る
/// - 変える: env, win
/// - 失敗: 変えうる env, win — 塗る途中で止まる
fn stroke_segment_fixed(win: &mut Windows, env: &mut Env<'_>, target: &super::draw::Target, p0: (i64, i64), p1: (i64, i64), color: u32) -> Result<(), End> {
    // 格子交差量子化 (GDI.LINE.GIQ — kikizake のモデル): 画素は線分がその菱形
    // (開いた |dx|+|y| < 1/2 に右と下の角を足したもの) を横切れば灯り、線分が菱形の
    // 中で終わるなら灯らない。ちょうど対角に沿う線は下の辺の規則
    let (dx, dy) = (i128::from(p1.0.wrapping_sub(p0.0)), i128::from(p1.1.wrapping_sub(p0.1)));
    if dx == 0 && dy == 0 {
        return Ok(());
    }
    let px = |v: i64| v.div_euclid(16);
    let (x0, x1) = (px(p0.0.min(p1.0)).wrapping_sub(1), px(p0.0.max(p1.0)).wrapping_add(2));
    let (y0, y1) = (px(p0.1.min(p1.1)).wrapping_sub(1), px(p0.1.max(p1.1)).wrapping_add(2));
    let (ax, ay) = (i128::from(p0.0), i128::from(p0.1));
    let end = (i128::from(p1.0), i128::from(p1.1));
    let diagonal = dx.abs() == dy.abs() && p0.0.wrapping_add(if dx == dy { p0.1.wrapping_neg() } else { p0.1 }).rem_euclid(16) == 8;
    // 角 (x, y) が線分の上 — 共線で両端の間
    let on = |x: i128, y: i128| -> bool {
        let (ux, uy) = (x.wrapping_sub(ax), y.wrapping_sub(ay));
        dx.wrapping_mul(uy).wrapping_sub(dy.wrapping_mul(ux)) == 0 && (0..=dx.wrapping_mul(dx).wrapping_add(dy.wrapping_mul(dy))).contains(&ux.wrapping_mul(dx).wrapping_add(uy.wrapping_mul(dy)))
    };
    let inside = |p: (i128, i128), c: (i128, i128)| -> bool { p.0.wrapping_sub(c.0).abs().wrapping_add(p.1.wrapping_sub(c.1).abs()) < 8 || p == (c.0.wrapping_add(8), c.1) || p == (c.0, c.1.wrapping_add(8)) };
    // 線分から c への最小の L1 距離は端か x/y が c を横切るところ — t = n/d で比較
    let crosses = |c: (i128, i128)| -> bool {
        let (ox, oy) = (ax.wrapping_sub(c.0), ay.wrapping_sub(c.1));
        let mut ts: Vec<(i128, i128)> = vec![(0, 1), (1, 1)];
        if dx != 0 {
            ts.push(if dx > 0 { (ox.wrapping_neg(), dx) } else { (ox, dx.wrapping_neg()) });
        }
        if dy != 0 {
            ts.push(if dy > 0 { (oy.wrapping_neg(), dy) } else { (oy, dy.wrapping_neg()) });
        }
        ts.iter().any(|&(n, d)| (0..=d).contains(&n) && ox.wrapping_mul(d).wrapping_add(n.wrapping_mul(dx)).abs().wrapping_add(oy.wrapping_mul(d).wrapping_add(n.wrapping_mul(dy)).abs()) < 8i128.wrapping_mul(d)) || on(c.0.wrapping_add(8), c.1) || on(c.0, c.1.wrapping_add(8))
    };
    if diagonal {
        // 対角はどの開いた菱形にも触れない — 下の辺 (x-y なら左下・x+y なら右下) に
        // 沿う画素を灯す。ただし端を持つ画素は除く
        let (lo, hi) = (p0.0.min(p1.0), p0.0.max(p1.0));
        for y in y0..=y1 {
            for x in x0..=x1 {
                let (cx, cy) = (x.wrapping_mul(16), y.wrapping_mul(16));
                let (ex0, ex1) = if dx == dy { (cx.wrapping_sub(8), cx) } else { (cx, cx.wrapping_add(8)) };
                let on_line = dx.wrapping_mul(i128::from(cy.wrapping_sub(p0.1))) == dy.wrapping_mul(i128::from((if dx == dy { cx.wrapping_sub(8) } else { cx.wrapping_add(8) }).wrapping_sub(p0.0)));
                if on_line && lo.max(ex0) <= hi.min(ex1) && !(ex0..=ex1).contains(&p1.0) {
                    paint_stroke_pixel(win, env, target, x, y, color)?;
                }
            }
        }
        return Ok(());
    }
    for y in y0..=y1 {
        for x in x0..=x1 {
            let c = (i128::from(x).wrapping_mul(16), i128::from(y).wrapping_mul(16));
            if crosses(c) && !inside(end, c) {
                paint_stroke_pixel(win, env, target, x, y, color)?;
            }
        }
    }
    Ok(())
}

/// 切り上げの除算 (符号つき・分母は 0 以外)。
/// # 契約
/// - 前: `b != 0`
/// - 後: a/b の切り上げ
fn ceil_div_general(a: i128, b: i128) -> i128 {
    let q = a.checked_div(b).unwrap_or(0);
    if a.checked_rem(b).unwrap_or(0) != 0 && (a < 0) == (b < 0) { q.wrapping_add(1) } else { q }
}

/// 輪郭の 1 画素をペンで塗る — クリップで切って色を書く。
/// # 契約
/// - 前: 座標は装置の画素
/// - 拒む: 画素を書けなければ `End`
/// - 後: 画素をペンの色で塗る
/// - 変える: env, win
/// - 失敗: 変えうる env, win
fn paint_stroke_pixel(win: &mut Windows, env: &mut Env<'_>, target: &super::draw::Target, x: i64, y: i64, color: u32) -> Result<(), End> {
    use super::surface::Area;
    let area = Area { left: x, top: y, right: x.saturating_add(1), bottom: y.saturating_add(1) };
    for part in target.clip.intersect(area).areas().to_vec() {
        super::draw::paint(win, env, &target.pixels, part, |_, _, _| Ok(color))?;
    }
    Ok(())
}

/// 図ごとの閉じの印 — 図の最後の点が CLOSEFIGURE を持てば true。
/// # 契約
/// - 前: なし
/// - 拒む: 失敗しない
/// - 後: 図ごとの閉じの印 — 図のどこかの点が CLOSEFIGURE を持てば true
fn close_flags(win: &Windows, dc: u32) -> Vec<bool> {
    let mut flags: Vec<bool> = Vec::new();
    let mut cur = false;
    for &(_, _, kind) in closed_path(win, dc).map(|path| path.points.as_slice()).unwrap_or(&[]) {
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

/// パスを捨てる — 描画系の関数はパスを消費する (kikizake path draw-0: strokepath の後 getpath は -1)。
/// # 契約
/// - 前: なし
/// - 拒む: 失敗しない
/// - 後: パスを捨てる
/// - 変える: win.gdi
fn discard_path(win: &mut Windows, dc: u32) {
    if let Some(state) = win.gdi.dc_state_mut(Hgdi(dc)) {
        state.path = None;
    }
}

/// # 契約
/// - 前: なし
/// - 拒む: 帯を読み書きできなければ `End`
/// - 後: 図をブラシで塗ってパスを消費し TRUE。閉じたパスが無ければ FALSE
/// - 変える: env, win
/// - 失敗: 変えうる env, win — 描く途中で止まる
pub(super) fn fill_path(win: &mut Windows, env: &mut Env<'_>, _: At, [dc]: [u32; 1]) -> Result<Reply, End> {
    const API: &str = "FillPath";
    // 固定小数点 (1/16) のまま走査する — 実機の FillPath は領域と同じ走査規則
    // (draw-4-fillpath: 楕円の行の区間が RGNDATA と一致)。整数に丸めると左端がずれる
    let figures = match closed_path(win, dc) {
        Some(path) => figures_scaled(&path.points),
        None => return Ok(Reply::Return(FALSE)),
    };
    let winding = win.gdi.dc_ref(Hgdi(dc)).is_some_and(|state| state.attributes.polyfill == 2);
    let target = super::draw::target(win, API, dc)?;
    let brush = super::draw::selected_brush(win, &target.dc)?;
    let pat = super::draw::pattern(win, API, brush.clone(), &target.pixels, &target.dc.attributes, target.dc.palette)?;
    let hollow = matches!(brush, super::Brush::Hollow);
    let loops: Vec<Vec<(i64, i64)>> = figures.into_iter().filter(|figure| figure.len() >= 2).collect();
    if !loops.is_empty() {
        // 頂点が全部整数の画素なら整数の走査 (領域と同じく — kikizake rgn.rs)
        if loops.iter().all(|f| f.iter().all(|v| v.0 % 16 == 0 && v.1 % 16 == 0)) {
            let intloops: Vec<Vec<(i64, i64)>> = loops.iter().map(|f| f.iter().map(|v| (v.0 / 16, v.1 / 16)).collect()).collect();
            super::draw::scan_fill_integer(win, env, &target, &intloops, winding, &pat, hollow)?;
        } else {
            super::draw::scan_fill_scaled(win, env, &target, super::draw::ScanFill { loops: &loops, winding, pat: &pat, hollow, shift: 4 })?;
        }
    }
    discard_path(win, dc);
    Ok(Reply::Return(TRUE))
}

/// # 契約
/// - 前: なし
/// - 拒む: 帯を読み書きできなければ `End`
/// - 後: 図をブラシで塗り輪郭をペンで引いてパスを消費し TRUE。閉じたパスが無ければ FALSE
/// - 変える: env, win
/// - 失敗: 変えうる env, win — 描く途中で止まる
pub(super) fn stroke_and_fill_path(win: &mut Windows, env: &mut Env<'_>, at: At, [dc]: [u32; 1]) -> Result<Reply, End> {
    // 塗りと輪郭の両方 — パスは一度だけ消費するので内側で個別には捨てない
    let mut points = match closed_path(win, dc) {
        Some(path) => path.points.clone(),
        None => return Ok(Reply::Return(FALSE)),
    };
    fill_path(win, env, at, [dc])?;
    // 塗りでパスは消えた — 輪郭は取っておいた点で引く。
    // StrokeAndFillPath の輪郭は全ての図を閉じる (draw-0-strokefill: 閉じ印の無い三角形でも
    // 閉じる辺が出る — StrokePath 単独では出ない)。図の終わり (次が moveto か終端) に印を足す
    let n = points.len();
    for i in 0..n {
        let figure_end = if i.wrapping_add(1) == n { true } else { points.get(i.wrapping_add(1)).is_some_and(|p| p.2 & 6 == PT_MOVETO) };
        if figure_end
            && let Some(p) = points.get_mut(i)
        {
            p.2 |= PT_CLOSEFIGURE;
        }
    }
    if let Some(state) = win.gdi.dc_state_mut(Hgdi(dc)) {
        state.path = Some(PathData { points, recording: false, pending_move: None });
    }
    stroke_path(win, env, at, [dc])
}

/// DC の面の大きさ (装置の座標) — 暗黙の clip の実体化に使う。
/// # 契約
/// - 前: なし
/// - 拒む: 失敗しない
/// - 後: ビットマップか DIB の大きさ。分からなければ None
/// - 変える: なし
fn surface_bounds(win: &Windows, dc: u32) -> Option<super::surface::Area> {
    let state = win.gdi.dc_ref(Hgdi(dc))?;
    let super::Surface::Bitmap(handle) = state.surface else {
        return None;
    };
    match win.gdi.bitmap(handle)? {
        super::Bitmap::Dib(dib) => Some(dib.layout.bounds()),
        super::Bitmap::Device(device) => Some(super::surface::Area { left: 0, top: 0, right: i64::from(device.width), bottom: i64::from(device.height.cast_signed().abs()) }),
        super::Bitmap::Default => None,
    }
}

/// # 契約
/// - 前: なし
/// - 拒む: なし
/// - 後: パスの領域を clip にモードで組み合わせてパスを消費し TRUE。閉じたパスが無いかモードが範囲外なら FALSE
/// - 変える: win
/// - 失敗: 何も変えない
pub(super) fn select_clip_path(win: &mut Windows, _: &mut Env<'_>, _: At, [dc, mode]: [u32; 2]) -> Result<Reply, End> {
    use super::regions::{Mode, combine_scanline};
    if closed_path(win, dc).is_none() {
        return Ok(Reply::Return(FALSE));
    }
    let Some(rgn) = region_of_path(win, dc) else {
        return Ok(Reply::Return(FALSE));
    };
    let Some(mode) = Mode::of(mode) else {
        return Ok(Reply::Return(FALSE));
    };
    // clip が無いときの XOR・DIFF は面の全体から引く — 暗黙の clip は面の大きさ
    // (kikizake path clip-4/6/7: 弧の形が抜けた複雑な領域になり clipbox は 3)
    let implicit = surface_bounds(win, dc);
    let Some(current) = win.gdi.dc_state_mut(Hgdi(dc)) else {
        return Ok(Reply::Return(FALSE));
    };
    // 領域を据える規則は ExtSelectClipRgn と同じ — clip が無ければ AND・COPY はそのまま (rgprobe24)
    // 領域を据えられたかに関わらず、成功ならパスは消費される (gdipath.golden selclip.after)
    let consume = |win: &mut Windows| {
        if let Some(state) = win.gdi.dc_state_mut(Hgdi(dc)) {
            state.path = None;
        }
    };
    let combined = match (&current.clip, mode) {
        (None, Mode::Copy) | (None, Mode::And) => rgn,
        (None, _) => {
            let Some(bounds) = implicit else {
                consume(win);
                return Ok(Reply::Return(TRUE));
            };
            combine_scanline(&[bounds], rgn.areas(), mode)
        },
        (Some(_), Mode::Copy) => rgn,
        (Some(clip), _) => combine_scanline(clip.areas(), rgn.areas(), mode),
    };
    current.clip = Some(combined);
    consume(win);
    Ok(Reply::Return(TRUE))
}

/// # 契約
/// - 前: なし
/// - 拒む: なし
/// - 後: パスの領域のハンドルを返してパスを消費する。閉じたパスが無ければ 0
/// - 変える: win.gdi
/// - 失敗: 何も変えない
pub(super) fn path_to_region(win: &mut Windows, _: &mut Env<'_>, _: At, [dc]: [u32; 1]) -> Result<Reply, End> {
    const API: &str = "PathToRegion";
    if closed_path(win, dc).is_none_or(|path| path.points.is_empty()) {
        // 空のパスは領域を作らず 0 — それでもパスは消費される (order-3)
        discard_path(win, dc);
        return Ok(Reply::Return(0));
    }
    let Some(region) = region_of_path(win, dc) else {
        return Ok(Reply::Return(0));
    };
    use super::regions::insert_region;
    let handle = insert_region(win, API, region);
    // 成功ならパスは消費される (gdipath.golden pathrgn.after)
    if let Some(state) = win.gdi.dc_state_mut(Hgdi(dc)) {
        state.path = None;
    }
    Ok(Reply::Return(handle))
}

/// 速い充填の図形か — 1 図形で 40 点以下、y の向きが上がって下がる転回を 2 回までしか
/// しない (GDI.RGN.LOOSE — kikizake のモデル)。転回のない図形は領域の下端が緩まない。
/// # 契約
/// - 前: `figures` は 28.4 の頂点列
/// - 拒む: 失敗しない
/// - 後: 速い充填なら true
/// - 変える: なし
/// - 失敗: 何も変えない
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
    let d: Vec<bool> = (0..n).filter_map(|i| {
        let (a, b) = (ys.get(i).copied().unwrap_or(0), ys.get(i.wrapping_add(1).checked_rem(n).unwrap_or(0)).copied().unwrap_or(0));
        (a != b).then_some(b > a)
    }).collect();
    if d.is_empty() {
        return true;
    }
    let turns = (0..d.len()).filter(|&i| d.get(i).copied().unwrap_or(false) != d.get(i.wrapping_add(1).checked_rem(d.len()).unwrap_or(0)).copied().unwrap_or(false)).count();
    turns <= 2
}

/// パスから領域を組み立てる — 図は暗に閉じ、ベジェは展開し、塗りの規則で走査する。
/// # 契約
/// - 前: なし
/// - 拒む: 失敗しない
/// - 後: パスの領域。閉じたパスが無ければ None
/// - 変える: なし
/// - 失敗: 何も変えない
fn region_of_path(win: &Windows, dc: u32) -> Option<super::surface::Region> {
    let winding = win.gdi.dc_ref(Hgdi(dc)).is_some_and(|state| state.attributes.polyfill == 2);
    let points = &closed_path(win, dc)?.points;
    let figures = figures_scaled(points);
    use super::regions::{Mode, combine_scanline, polygon_rows_integer_pub, polygon_rows_scaled_pub};
    use super::surface::Region;
    let mut region: Region = combine_scanline(&[], &[], Mode::Or);
    let mut ymax = i64::MIN;
    // 頂点が全部整数の画素なら整数の走査 (X11 式 Bresenham) — 図は一緒に走査する
    // (kikizake rgn.rs: 厳密な有理数の交差とは別の規則。curve-120 群の sliver で確定)
    let whole = figures.iter().all(|f| f.iter().all(|v| v.0 % 16 == 0 && v.1 % 16 == 0));
    if whole {
        let intfigs: Vec<Vec<(i64, i64)>> = figures.iter().map(|f| f.iter().map(|v| (v.0 / 16, v.1 / 16)).collect()).collect();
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
        let bottom = ymax.div_euclid(16).wrapping_add(i64::from(ymax.rem_euclid(16) != 0));
        if !fast_fill_figures(&figures) {
            region = region.with_extended_bottom(bottom);
        }
    }
    Some(region)
}

/// # 契約
/// - 前: なし
/// - 拒む: kome の失敗なら `End`
/// - 後: 限界を据えて TRUE。old が NULL でなければ前の値を書く。DC が NULL なら FALSE
/// - 変える: env, win
/// - 失敗: 変えうる env — 書く途中で止まる
pub(super) fn set_miter_limit(win: &mut Windows, env: &mut Env<'_>, _: At, [dc, limit, old]: [u32; 3]) -> Result<Reply, End> {
    if f32::from_bits(limit) < 1.0 {
        // 限界は 1.0 未満を拒む — 前の値は書かれない (miter ケース)
        return Ok(Reply::Return(FALSE));
    }
    let Some(state) = win.gdi.dc_state_mut(Hgdi(dc)) else {
        return Ok(Reply::Return(FALSE));
    };
    let previous = state.miter_limit;
    state.miter_limit = limit;
    if old != 0 {
        let bits = previous.to_le_bytes();
        if !write_guest(win, env, old, &bits)? {
            return Ok(Reply::Return(FALSE));
        }
    }
    Ok(Reply::Return(TRUE))
}

/// # 契約
/// - 前: なし
/// - 拒む: kome の失敗なら `End`
/// - 後: 限界を書いて TRUE
/// - 変える: env, win
/// - 失敗: 変えうる env — 書く途中で止まる
pub(super) fn get_miter_limit(win: &mut Windows, env: &mut Env<'_>, _: At, [dc, out]: [u32; 2]) -> Result<Reply, End> {
    let Some(state) = win.gdi.dc_ref(Hgdi(dc)) else {
        return Ok(Reply::Return(FALSE));
    };
    if out == 0 {
        return Ok(Reply::Return(FALSE));
    }
    if !write_guest(win, env, out, &state.miter_limit.to_le_bytes())? {
        return Ok(Reply::Return(FALSE));
    }
    Ok(Reply::Return(TRUE))
}

