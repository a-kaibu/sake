//! パスへの図形の記録 — 描画のプリミティブを装置の座標の点と種類の列にする。
//! 楕円と円弧はベジェに展開する (kikizake path: 制御点は k = 4/3·tan(π/8) の四分円モデルで実機と一致)。
//! 座標は論理の小数のまま世界変換と写像を掛け、半は上で一度だけ丸める (xform と同じ規則)。

use super::path::{PT_BEZIERTO, PT_CLOSEFIGURE, PT_LINETO, PT_MOVETO};
use super::Hgdi;
use crate::end::End;
use crate::win::{Env, Windows};

/// 円弧の図形の引数 — 箱と半径方向の2点と種類。
pub(super) struct ArcShape {
    /// 箱 (左・上・右・下)。
    pub bx: (i32, i32, i32, i32),
    /// 始点の方向。
    pub start: (i32, i32),
    /// 終点の方向。
    pub end: (i32, i32),
    /// 種類 — 0 は弧・1 は弓形・2 は扇・3 は ArcTo。
    pub kind: u32,
}

// ---- 図形の記録 ----

/// 論理の小数の座標を装置の座標にする — 写像のパイプラインと同じ順序で、丸めずに連続のまま
/// (パスは連続の装置の座標で記録し、GetPath が逆変換して一度だけ丸める — kikizake path ellipsebig)。
/// # 契約
/// - 前: x, y は論理の座標
/// - 拒む: 失敗しない
/// - 後: 世界変換と窓・表示域の写像を掛けた連続の装置の座標
pub(super) fn transform(win: &Windows, dc: u32, x: f64, y: f64) -> (f64, f64) {
    let Some(state) = win.gdi.dc_ref(Hgdi(dc)) else {
        return (x, y);
    };
    let m = &state.mapping;
    let (wx, wy) = if m.world == super::Xform::IDENTITY {
        (x, y)
    } else {
        let widen = |bits: u32| f64::from(f32::from_bits(bits));
        let w = &m.world;
        let (m11, m12) = (widen(w.m11), widen(w.m12));
        let (m21, m22) = (widen(w.m21), widen(w.m22));
        let (dx, dy) = (widen(w.dx), widen(w.dy));
        (x * m11 + y * m21 + dx, x * m12 + y * m22 + dy)
    };
    let axis = |value: f64, window: i32, viewport_ext: i32, window_ext: i32, viewport: i32| -> f64 {
        let shifted = value - f64::from(window);
        let scaled = if window_ext == 0 { shifted } else { shifted * f64::from(viewport_ext) / f64::from(window_ext) };
        scaled + f64::from(viewport)
    };
    let dx = axis(wx, state.window.0, m.viewport_ext.0, m.window_ext.0, state.viewport.0);
    let dy = axis(wy, state.window.1, m.viewport_ext.1, m.window_ext.1, state.viewport.1);
    (dx, dy)
}

/// 連続の装置の座標を論理の座標に戻す — transform の逆。GetPath が点を出すときに使う
/// (kikizake path ellipsebig: 16 対 1 の写像で記録した点は 16 倍のスケールで出る)。
/// # 契約
/// - 前: x, y は連続の装置の座標
/// - 拒む: 失敗しない
/// - 後: 窓・表示域の写像と世界変換の逆を掛けた連続の論理の座標
pub(super) fn untransform(win: &Windows, dc: u32, x: f64, y: f64) -> (f64, f64) {
    let Some(state) = win.gdi.dc_ref(Hgdi(dc)) else {
        return (x, y);
    };
    let m = &state.mapping;
    let axis = |value: f64, window: i32, viewport_ext: i32, window_ext: i32, viewport: i32| -> f64 {
        if viewport_ext == 0 {
            return value;
        }
        let shifted = value - f64::from(viewport);
        shifted * f64::from(window_ext) / f64::from(viewport_ext) + f64::from(window)
    };
    let wx = axis(x, state.window.0, m.viewport_ext.0, m.window_ext.0, state.viewport.0);
    let wy = axis(y, state.window.1, m.viewport_ext.1, m.window_ext.1, state.viewport.1);
    if m.world == super::Xform::IDENTITY {
        return (wx, wy);
    }
    let widen = |bits: u32| f64::from(f32::from_bits(bits));
    let w = &m.world;
    let (m11, m12) = (widen(w.m11), widen(w.m12));
    let (m21, m22) = (widen(w.m21), widen(w.m22));
    let (dx, dy) = (widen(w.dx), widen(w.dy));
    let det = m11 * m22 - m12 * m21;
    if det == 0.0 {
        return (wx, wy);
    }
    let (sx, sy) = (wx - dx, wy - dy);
    ((sx * m22 - sy * m21) / det, (sy * m11 - sx * m12) / det)
}

/// 入力の点の変換 — 論理の整数を変換して半は上で整数の装置に丸める
/// (実機プローブ: 16 対 1 の写像で論理 9 は装置 1 に丸まり逆変換で 16 に出る — 入力の点は整数の装置画素)。
/// # 契約
/// - 前: x, y は論理の整数の座標
/// - 拒む: 失敗しない
/// - 後: 変換して半は上で丸めた整数の値の装置の座標
pub(super) fn transform_input(win: &Windows, dc: u32, x: i32, y: i32) -> (f64, f64) {
    let (tx, ty) = transform(win, dc, f64::from(x), f64::from(y));
    (sat_i32(tx), sat_i32(ty))
}

/// 連続の値を半は上で整数に丸めた小数 — i32 に収まらなければ飽和する。
/// # 契約
/// - 前: なし
/// - 拒む: 失敗しない
/// - 後: 半は上で丸めた整数の値の小数 (i32 に飽和)
fn sat_i32(v: f64) -> f64 {
    let r = super::xform::round_half_up(v);
    f64::from(i32::try_from(r).unwrap_or(if v < 0.0 { i32::MIN } else { i32::MAX }))
}

/// 入力の箱を装置の箱にする — 2 つの角を変換して整数に丸め、逆転は正規化する
/// (実機プローブ: 生成は装置の空間で起きる — 楕円の中心は装置で -0.5 になる)。
/// # 契約
/// - 前: (l, t, r, b) は論理の整数の箱
/// - 拒む: 失敗しない
/// - 後: 装置の箱 (l <= r, t <= b)
fn device_box(win: &Windows, dc: u32, l: i32, t: i32, r: i32, b: i32) -> (f64, f64, f64, f64) {
    let (l, r) = if l > r { (r, l) } else { (l, r) };
    let (t, b) = if t > b { (b, t) } else { (t, b) };
    let (dl, dt) = transform_input(win, dc, l, t);
    let (dr, db) = transform_input(win, dc, r, b);
    let (dl, dr) = if dl > dr { (dr, dl) } else { (dl, dr) };
    let (dt, db) = if dt > db { (db, dt) } else { (dt, db) };
    (dl, dt, dr, db)
}

/// 生成した点の量子化 — 1/16 装置の格子に ceil で揃える
/// (実機プローブ: 楕円の制御点は連続の値より大きい側の 1/16 に揃う — w320 で連続 1401.43/16 が 1402/16 に)。
/// # 契約
/// - 前: v は生成した連続の装置の座標
/// - 拒む: 失敗しない
/// - 後: 1/16 の格子に ceil で揃えた値
pub(super) fn ceil16(v: f64) -> f64 {
    // 量子化は符号で矛盾する証拠がある (正は ceil・負は掃引で ceil だが ellipsebig の左側は floor を要求)
    // — 真のモデルは固定小数点の逐次算術と見られる深井戸。いったん素通しにする (kikizake path v12 115 < v11 120)。
    v
}

/// 写像の軸ごとの倍率 — 長さの変換に使う (世界変換は見ない近似 — 異方性の長さは深井戸)。
/// # 契約
/// - 前: なし
/// - 拒む: 失敗しない
/// - 後: (x の倍率, y の倍率) — 表示域の伸幅/窓の伸幅。窓の伸幅が 0 なら 1
fn scale_factor(win: &Windows, dc: u32) -> (f64, f64) {
    let Some(state) = win.gdi.dc_ref(Hgdi(dc)) else {
        return (1.0, 1.0);
    };
    let m = &state.mapping;
    let axis = |window_ext: i32, viewport_ext: i32| -> f64 {
        if window_ext == 0 { 1.0 } else { f64::from(viewport_ext) / f64::from(window_ext) }
    };
    (axis(m.window_ext.0, m.viewport_ext.0), axis(m.window_ext.1, m.viewport_ext.1))
}

/// 記録の途中のパスに点を足す (連続の装置の座標)。
/// # 契約
/// - 前: x, y は連続の装置の座標
/// - 拒む: 失敗しない
/// - 後: 記録の途中のパスに点を足す。パスが無ければ何もしない
/// - 変える: win
fn push(win: &mut Windows, dc: u32, x: f64, y: f64, kind: u8) {
    if let Some(state) = win.gdi.dc_state_mut(Hgdi(dc)) {
        super::path::record_device_point(state, x, y, kind);
    }
}

/// 円弧をベジェの列にする — 角度は度で、点は (cx + rx·cosθ, cy - ry·sinθ)。
/// start から end へ (end > start) を 90 度ごとに区切る。返す列は (制御点1, 制御点2, 終点) の繰り返し。
/// # 契約
/// - 前: end_deg は start_deg 以上
/// - 拒む: 失敗しない
/// - 後: 90 度ごとに区切った円弧のベジェの列 (制御点1, 制御点2, 終点 の繰り返し)
fn arc_beziers(cx: f64, cy: f64, rx: f64, ry: f64, start_deg: f64, end_deg: f64) -> Vec<(f64, f64)> {
    arc_beziers_sweep(cx, cy, rx, ry, start_deg, end_deg)
}

/// 度の三角関数 — 90 の倍数では正確な値に吸着する。浮動小数点の cos(270°) は 0 でなく微小な負で、
/// 中心の .5 の丸めが上下で割れるのを防ぐ (gdipath.golden rec.ellipse.9 — 下端も上端も x は 7)。
/// # 契約
/// - 前: なし
/// - 拒む: 失敗しない
/// - 後: (sin, cos) — deg が 90 の倍数なら正確な値
pub(super) fn qtrig(deg: f64) -> (f64, f64) {
    if deg % 90.0 == 0.0 {
        let q = (deg / 90.0).rem_euclid(4.0);
        if q == 0.0 {
            return (0.0, 1.0);
        }
        if q == 1.0 {
            return (1.0, 0.0);
        }
        if q == 2.0 {
            return (0.0, -1.0);
        }
        return (-1.0, 0.0);
    }
    let rad = deg * (std::f64::consts::PI / 180.0);
    (rad.sin(), rad.cos())
}

/// 1 区切りの円弧のベジェ (制御点1, 制御点2, 終点) を足す。delta の符号が進行の向きを担う
/// (kikizake path anglearc — 負の掃引でも同じ quantization)。
/// # 契約
/// - 前: a0 と a1 は度
/// - 拒む: 失敗しない
/// - 後: 区切りの 3 点を out に足す
/// - 変える: out
fn arc_segment(cx: f64, cy: f64, rx: f64, ry: f64, a0: f64, a1: f64, out: &mut Vec<(f64, f64)>) {
    let rad = std::f64::consts::PI / 180.0;
    let delta = a1 - a0;
    let k = 4.0 / 3.0 * ((delta / 4.0) * rad).tan();
    let (s0, c0) = qtrig(a0);
    let (s1, c1) = qtrig(a1);
    let (p0x, p0y) = (cx + rx * c0, cy - ry * s0);
    let (p3x, p3y) = (cx + rx * c1, cy - ry * s1);
    let (t0x, t0y) = (-rx * s0, -ry * c0);
    let (t1x, t1y) = (-rx * s1, -ry * c1);
    out.push((p0x + k * t0x, p0y + k * t0y));
    out.push((p3x - k * t1x, p3y - k * t1y));
    out.push((p3x, p3y));
}

/// 掃引つきの円弧 — end < start なら角度の減る向きに区切る。k の符号が進行の向きを担うので
/// 制御点の式は増える向きと同じ (kikizake path anglearc — 負の掃引でも同じ quantization)。
/// # 契約
/// - 前: なし
/// - 拒む: 失敗しない
/// - 後: 掃引の向きに区切った円弧のベジェの列
fn arc_beziers_sweep(cx: f64, cy: f64, rx: f64, ry: f64, start_deg: f64, end_deg: f64) -> Vec<(f64, f64)> {
    let forward = end_deg >= start_deg;
    let mut out = Vec::new();
    let mut a0 = start_deg;
    while if forward { a0 < end_deg - 1e-9 } else { a0 > end_deg + 1e-9 } {
        let boundary = if forward { (a0 / 90.0).floor() * 90.0 + 90.0 } else { (a0 / 90.0).ceil() * 90.0 - 90.0 };
        let a1 = if forward { end_deg.min(boundary) } else { end_deg.max(boundary) };
        // 角度の小さい区画は出ない (実験 — kikizake path anglearc-11/12/14: 0.75 度以下は無く
        // 1.0 度はある)。0.9 は仮の閾値 — 真の規則は量子化の格子と絡むかもしれない
        if (a1 - a0).abs() >= 0.9 {
            arc_segment(cx, cy, rx, ry, a0, a1, &mut out);
        }
        a0 = a1;
    }
    out
}

/// AngleArc の記録 — 今の位置から円弧の始点への線と、円弧のベジェ (kikizake path anglearc)。
/// 半径は円なので楕円の箱の規約は関係ない。角度は度で掃引の正は反時計回り (y 下向き)。
/// # 契約
/// - 前: 記録の途中であること
/// - 拒む: 失敗しない
/// - 後: 今の位置から円弧の始点への線と円弧のベジェを足す。パスが空なら今の位置の moveto が先
/// - 変える: win
pub(super) fn record_angle_arc(win: &mut Windows, dc: u32, cx: f64, cy: f64, radius: f64, start_deg: f64, sweep_deg: f64) {
    // 中心は入力の点 — 整数の装置に。半径は長さなので倍率で伸ばす (近似 — 異方性は深井戸)
    let (dcx, dcy) = {
        let (tx, ty) = transform(win, dc, cx, cy);
        (sat_i32(tx), sat_i32(ty))
    };
    let (sx_scale, _) = scale_factor(win, dc);
    let dradius = radius * sx_scale;
    let (st0, ct0) = qtrig(start_deg);
    // 浮動小数点の構築は 1/16 の格子に量子化して記録する — 記録は 28.4 固定小数点で、
    // GetPath の整数への丸めが効くのは量子化を通した値 (kikizake path anglearc-6-1:
    // 始点 25.489 は 28.4 で 25.5 になり GetPath で 26 — 素通しだと 25 になる)。
    // 半は上の丸めは境界で 3 件外れる (turn 系列) — 真の規則は切り捨てとも床とも違う深井戸
    let q16 = |v: f64| super::xform::round_half_up(v * 16.0) as f64 / 16.0;
    let (sx, sy) = (q16(dcx + dradius * ct0), q16(dcy - dradius * st0));
    let empty = win.gdi.dc_ref(Hgdi(dc)).is_none_or(|state| state.path.as_ref().is_none_or(|path| path.points.is_empty()));
    if empty {
        // 今の位置は論理の整数 — 入力の点として装置に変換する
        let (px, py) = win.gdi.dc_ref(Hgdi(dc)).map(|state| (state.attributes.position[0], state.attributes.position[1])).unwrap_or((0, 0));
        let (tx, ty) = transform_input(win, dc, px, py);
        push(win, dc, tx, ty, PT_MOVETO);
    }
    line_to_point(win, dc, sx, sy);
    let segs: Vec<(f64, f64)> = arc_beziers_sweep(dcx, dcy, dradius, dradius, start_deg, start_deg + sweep_deg).into_iter().map(|(x, y)| (q16(x), q16(y))).collect();
    if segs.is_empty() {
        // 掃引が無くても退化したベジェを 1 区画だけ出す (kikizake path anglearc-8/12:
        // 掃引 0 でも始点に制御点 3 つが並び、flatten で消える)
        push_beziers(win, dc, &[(sx, sy), (sx, sy), (sx, sy)], false);
    } else {
        // 掃引が 360 の倍数ちょうどでは両端に退化した区画が出る (kikizake path anglearc-4:
        // D45 90 180 270 0 45 D45 — 環の構築の端の区画が長さ 0 で残る)
        let full_turns = sweep_deg != 0.0 && sweep_deg % 360.0 == 0.0;
        let turns = (sweep_deg / 360.0).abs() as i32;
        if full_turns && turns >= 2 {
            // 2 回転以上は回転ごとの構築が連なる — 各回転は [退化・区画・退化] で、
            // 最後にさらに退化が 1 つ足りる (kikizake path anglearc-5-1: 掃引 720 で
            // D 4区画 D D 4区画 D D — 連結部の退化が 2 つ・末尾にも 2 つ)
            let step = if sweep_deg > 0.0 { 360.0 } else { -360.0 };
            for turn in 0..turns {
                let a0 = start_deg + step * turn as f64;
                let (s0, c0) = qtrig(a0);
                let (bx, by) = (q16(dcx + dradius * c0), q16(dcy - dradius * s0));
                push_beziers(win, dc, &[(bx, by), (bx, by), (bx, by)], false);
                let pieces: Vec<(f64, f64)> = arc_beziers_sweep(dcx, dcy, dradius, dradius, a0, a0 + step).into_iter().map(|(x, y)| (q16(x), q16(y))).collect();
                push_beziers(win, dc, &pieces, false);
                let (e0, f0) = qtrig(a0 + step);
                let (ex, ey) = (q16(dcx + dradius * f0), q16(dcy - dradius * e0));
                push_beziers(win, dc, &[(ex, ey), (ex, ey), (ex, ey)], false);
            }
            let (es, ec) = qtrig(start_deg + sweep_deg);
            let (fx, fy) = (q16(dcx + dradius * ec), q16(dcy - dradius * es));
            push_beziers(win, dc, &[(fx, fy), (fx, fy), (fx, fy)], false);
        } else {
            if full_turns {
                push_beziers(win, dc, &[(sx, sy), (sx, sy), (sx, sy)], false);
            }
            push_beziers(win, dc, &segs, false);
            if full_turns {
                let (es, ec) = qtrig(start_deg + sweep_deg);
                let (ex, ey) = (q16(dcx + dradius * ec), q16(dcy - dradius * es));
                push_beziers(win, dc, &[(ex, ey), (ex, ey), (ex, ey)], false);
            }
        }
    }
}

/// ベジェの列を記録する (装置の座標 — 生成した点は 1/16 の格子に揃える)。最後の点の種類を選べる。
/// # 契約
/// - 前: なし
/// - 拒む: 失敗しない
/// - 後: ベジェの列を量子化して足す。close なら最後の点に閉じる印
/// - 変える: win
fn push_beziers(win: &mut Windows, dc: u32, segs: &[(f64, f64)], close: bool) {
    let n = segs.len();
    for (i, &(x, y)) in segs.iter().enumerate() {
        let kind = if close && i + 1 == n { PT_BEZIERTO | PT_CLOSEFIGURE } else { PT_BEZIERTO };
        push(win, dc, ceil16(x), ceil16(y), kind);
    }
}

/// 円弧の向き — 反時計回り (1) なら true。
/// # 契約
/// - 前: なし
/// - 拒む: 失敗しない
/// - 後: 円弧の向きが反時計回り (ArcDirection が 1 か未設定) なら true
fn ccw(win: &Windows, dc: u32) -> bool {
    win.gdi.dc_ref(Hgdi(dc)).is_none_or(|state| state.attributes.arc_direction != 2)
}

/// 制御点の遠さの乗数 — win32k の bEllipse の厳密な 64 ビット乗算
/// (逆アセンブル: 成分ごとに `imul` で 0x729d7775 を掛けて算術的に 32 右へ — 床の規則。
/// 1 - 0x729d7775/2^32 ≈ 0.5522847499 で馴染みの四分円の制御点の距離)。
/// # 契約
/// - 前: v は 28.4 固定小数点の成分
/// - 拒む: 失敗しない
/// - 後: floor(v·0x729d7775/2^32) の符号つきの値
fn magic(v: i64) -> i64 {
    // 入力は 32 ビットの POINTFIX の値 — 符号を広げてから 64 ビットで掛けると溢れない
    (i64::from(v as i32) * 0x729d7775) >> 32
}

/// 32 ビットの POINTFIX の値に丸める — win32k は 32 ビットの整数で回し、巨大な箱は回り込む。
/// # 契約
/// - 前: なし
/// - 拒む: 失敗しない
/// - 後: 下位 32 ビットを符号つきに広げた値
/// - 変える: なし
/// - 失敗: 何も変えない
fn wrap32(v: i64) -> i64 {
    i64::from(v as i32)
}

/// 装置の整数の画素の値を 28.4 固定小数点にする。
/// # 契約
/// - 前: v は整数の値の小数
/// - 拒む: 失敗しない
/// - 後: 16 倍の整数
fn fix16(v: f64) -> i64 {
    // win32k は cvttsd2si で整数にする — 範囲外は 0x80000000 (integer indefinite)。
    // 28.4 への倍は 32 ビットで回り込む
    let i = if v >= -2147483648.0 && v < 2147483648.0 { v as i32 } else { i32::MIN };
    i64::from(i.wrapping_mul(16))
}

/// 楕円の記録 — moveto + 4 ベジェ (最後は close)。始点は右。
/// win32k の EBOX の構築の厳密な移植 (逆アセンブルと実機プローブで確定):
/// 変換した箱の 3 角から基底ベクトルを差分で作り、(v+1)>>1 で半減し、
/// 制御点の遠さは 64 ビットの床の乗算。全て 28.4 固定小数点の整数の算術。
/// # 契約
/// - 前: 記録の途中であること
/// - 拒む: 失敗しない
/// - 後: 楕円の moveto と 4 ベジェを足す (最後は閉じる印つき)。始点は右で向きは ArcDirection
/// - 変える: win
pub(super) fn record_ellipse(win: &mut Windows, dc: u32, left: i32, top: i32, right: i32, bottom: i32) {
    let (left, right) = if left > right { (right, left) } else { (left, right) };
    let (top, bottom) = if top > bottom { (bottom, top) } else { (top, bottom) };
    // 箱は入力の点 — 変換して整数の装置に丸めてから、装置の空間で生成する
    // (実機プローブ: 16 対 1 で ±1280 の箱は装置 ±80 の整数になり、中心は装置の -0.5 —
    // 論理で生成して変換すると中心は -0.5/16 になり合わない)
    let (dl, dt, dr, db) = device_box(win, dc, left, top, right, bottom);
    if dr <= dl || db <= dt {
        // 空の箱は何も記録しない (kikizake path arcfix-0: 幅 0 の ellipse は path 0)
        return;
    }
    // 28.4 固定小数点の角 — [l,r) の 1 は装置の画素 (16 固定単位)。第 4 角は差分で作る
    let (l, t) = (fix16(dl), fix16(dt));
    let (rr, bb) = (fix16(dr) - 16, fix16(db) - 16);
    let a = (rr, t);
    let bc = (l, t);
    let c = (l, bb);
    let wf = (wrap32(a.0 - bc.0), wrap32(a.1 - bc.1));
    let hf = (wrap32(bc.0 - c.0), wrap32(bc.1 - c.1));
    // 半減は (v+1)>>1 の算術シフト (逆アセンブルの inc+sar)
    let w = (wrap32(wf.0 + 1) >> 1, wrap32(wf.1 + 1) >> 1);
    let h = (wrap32(hf.0 + 1) >> 1, wrap32(hf.1 + 1) >> 1);
    // 第 4 角は全幅のベクトルで作る (逆アセンブル: D = BL + Wfull — 半減後の 2 倍では奇数でずれる)
    let d = (wrap32(c.0 + wf.0), wrap32(c.1 + wf.1));
    let center = (wrap32(wrap32(c.0 + w.0) + h.0), wrap32(wrap32(c.1 + w.1) + h.1));
    let mw = (magic(w.0), magic(w.1));
    let mh = (magic(h.0), magic(h.1));
    let add = |p: (i64, i64), u: (i64, i64)| (wrap32(p.0 + u.0), wrap32(p.1 + u.1));
    let sub = |p: (i64, i64), u: (i64, i64)| (wrap32(p.0 - u.0), wrap32(p.1 - u.1));
    // 反時計回り: 右→上→左→下→右。制御点は角に ±mw/±mh (実機 oracle と厳密一致)
    // 時計回り: 右→下→左→上→右 — magic は負めた h に掛ける (床の非対称で ±1 違う — 実機確定)
    let mhn = (magic(-h.0), magic(-h.1));
    let mut chain: Vec<(i64, i64)> = vec![add(center, w)];
    if ccw(win, dc) {
        chain.extend([sub(a, mh), sub(a, mw), sub(a, w)]);
        chain.extend([add(bc, mw), sub(bc, mh), sub(bc, h)]);
        chain.extend([add(c, mh), add(c, mw), add(c, w)]);
        chain.extend([sub(d, mw), add(d, mh), add(d, h)]);
    } else {
        chain.extend([sub(d, mhn), sub(d, mw), add(c, w)]);
        chain.extend([add(c, mw), sub(c, mhn), sub(bc, h)]);
        chain.extend([add(bc, mhn), add(bc, mw), sub(a, w)]);
        chain.extend([sub(a, mw), add(a, mhn), add(d, h)]);
    }
    let unfix = |v: i64| v as f64 / 16.0;
    let n = chain.len();
    for (i, (x, y)) in chain.iter().enumerate() {
        let kind = if i == 0 {
            PT_MOVETO
        } else if i + 1 == n {
            PT_BEZIERTO | PT_CLOSEFIGURE
        } else {
            PT_BEZIERTO
        };
        push(win, dc, unfix(*x), unfix(*y), kind);
    }
}

/// 装置の箱の中心と半径 — ellipse_geometry の小数版 (変換済みの箱は整数の値だが f64 で来る)。
/// # 契約
/// - 前: なし
/// - 拒む: 失敗しない
/// - 後: 中心と半径 (x, y, rx, ry)。[l,r) 規約で右と下は 1 内側
fn ellipse_geometry_f(left: f64, top: f64, right: f64, bottom: f64) -> (f64, f64, f64, f64) {
    ((left + right - 1.0) / 2.0, (top + bottom - 1.0) / 2.0, (right - left - 1.0) / 2.0, (bottom - top - 1.0) / 2.0)
}

/// sign つきの円弧 — ry の符号で向きを変える。
/// # 契約
/// - 前: end_deg は start_deg 以上
/// - 拒む: 失敗しない
/// - 後: ry の符号で向きを変えた円弧のベジェの列
fn arc_beziers_signed(cx: f64, cy: f64, rx: f64, ry: f64, start_deg: f64, end_deg: f64) -> Vec<(f64, f64)> {
    arc_beziers(cx, cy, rx, ry, start_deg, end_deg)
}

/// 矩形の記録 — 4 点。[l,r) 規約。向きで始点と回り方が変わる (kikizake path shape-2)。
/// # 契約
/// - 前: 記録の途中であること
/// - 拒む: 失敗しない
/// - 後: 矩形の 4 点を足す。逆転は正規化し、向きで始点と回り方が変わる
/// - 変える: win
pub(super) fn record_rectangle(win: &mut Windows, dc: u32, left: i32, top: i32, right: i32, bottom: i32) {
    // 逆転は正規化する (kikizake path shape-3 — 逆転した矩形は正規と同じ記録)
    let (left, right) = if left > right { (right, left) } else { (left, right) };
    let (top, bottom) = if top > bottom { (bottom, top) } else { (top, bottom) };
    // 箱は入力の点 — 整数の装置に丸めてから [l,r) の 1 は装置の単位で引く (楕円の中心の証拠と同じ)
    let (dl, dt, dr, db) = device_box(win, dc, left, top, right, bottom);
    let (r, b) = (dr - 1.0, db - 1.0);
    let counterclockwise = ccw(win, dc);
    // 反時計回り: 右上→左上→左下→右下。時計回り: 右下→左下→左上→右上
    let corners = if counterclockwise { [(r, dt), (dl, dt), (dl, b), (r, b)] } else { [(r, b), (dl, b), (dl, dt), (r, dt)] };
    for (i, (x, y)) in corners.iter().enumerate() {
        let kind = if i == 0 { PT_MOVETO } else if i == 3 { PT_LINETO | PT_CLOSEFIGURE } else { PT_LINETO };
        push(win, dc, ceil16(*x), ceil16(*y), kind);
    }
}

/// 角丸の矩形の記録 — 辺は線、角は 90 度のベジェ (kikizake path arcpath-0)。
/// 角の楕円は corner x corner の箱を [l,r) 規約で — 中心と半径は ellipse_geometry と同じ。
/// # 契約
/// - 前: 記録の途中であること
/// - 拒む: 失敗しない
/// - 後: 角をベジェ・辺を線として一周分足す (最後は閉じる印つき)
/// - 変える: win
pub(super) fn record_round_rect(win: &mut Windows, dc: u32, left: i32, top: i32, right: i32, bottom: i32, width: i32, height: i32) {
    use super::arc::{RoundRectSeg, roundrect_controls_dir};
    let counterclockwise = ccw(win, dc);
    // 箱の入力の点は整数の装置に丸める — 角の構築は win32k の整数規則 (arc.rs) をそのまま使う
    let (dl, dt, dr, db) = device_box(win, dc, left, top, right, bottom);
    let as_i64 = |v: f64| i64::try_from(super::xform::round_half_up(v - 0.5)).unwrap_or(if v < 0.0 { i64::MIN } else { i64::MAX });
    let (il, it, ir, ib) = (as_i64(dl), as_i64(dt), as_i64(dr), as_i64(db));
    // 幅か高さがちょうど 0 の箱は何も記録しない (arcpath-85・curve-158 — ±1 や逆転は構築する)
    if ir - il == 0 || ib - it == 0 {
        return;
    }
    let (start, segments) = roundrect_controls_dir(il, it, ir, ib, (width, height), !counterclockwise);
    // 28.4 固定小数点を連続の装置の座標に戻す (16 で割るだけ — 値は正確)
    let px = |p: (i64, i64)| (p.0 as f64 / 16.0, p.1 as f64 / 16.0);
    // 区間の列を点の列にほぐす: (点, 種類) — ベジェは 3 点ずつ
    let mut chain: Vec<((i64, i64), u8)> = Vec::new();
    let mut junctions: Vec<(i64, i64)> = vec![start];
    for segment in &segments {
        match segment {
            RoundRectSeg::Bezier(q) => {
                chain.push((q[0], PT_BEZIERTO));
                chain.push((q[1], PT_BEZIERTO));
                chain.push((q[2], PT_BEZIERTO));
                junctions.push(q[2]);
            }
            RoundRectSeg::Line(end) => {
                chain.push((*end, PT_LINETO));
                junctions.push(*end);
            }
        }
    }
    if counterclockwise {
        let (sx, sy) = px(start);
        push(win, dc, sx, sy, PT_MOVETO);
        let n = chain.len();
        for (i, &(p, kind)) in chain.iter().enumerate() {
            let kind = if i + 1 == n { kind | PT_CLOSEFIGURE } else { kind };
            let (x, y) = px(p);
            push(win, dc, x, y, kind);
        }
    } else {
        // 時計回りは反時計回りの輪郭を厳密に逆順にたどる (kikizake path rrgrid-100:
        // 始点は反時計回りの最後の角の終わり・終点は反時計回りの始点)。
        // ベジェの逆順は制御点の 2 つを入れ替える。区間の列を逆向きにたどり、
        // 各区間の終点は 1 つ前の区間の終わり (最初は輪郭の始点)
        let ends: Vec<(i64, i64)> = junctions.clone();
        let first = junctions.last().copied().unwrap_or(start);
        let mut out: Vec<((i64, i64), u8)> = Vec::new();
        for (i, segment) in segments.iter().enumerate().rev() {
            // この区間の始まりは 1 つ前の区間の終わり (最初の区間なら輪郭の始点)
            let begin = if i == 0 { start } else { ends[i] };
            match segment {
                RoundRectSeg::Bezier(q) => {
                    out.push((q[1], PT_BEZIERTO));
                    out.push((q[0], PT_BEZIERTO));
                    out.push((begin, PT_BEZIERTO));
                }
                RoundRectSeg::Line(_) => {
                    out.push((begin, PT_LINETO));
                }
            }
        }
        let (sx, sy) = px(first);
        push(win, dc, sx, sy, PT_MOVETO);
        let n = out.len();
        for (i, &(p, kind)) in out.iter().enumerate() {
            let kind = if i + 1 == n { kind | PT_CLOSEFIGURE } else { kind };
            let (x, y) = px(p);
            push(win, dc, x, y, kind);
        }
    }
}

/// 線の点を足す (装置の座標・閉じなし)。
/// # 契約
/// - 前: x, y は装置の座標
/// - 拒む: 失敗しない
/// - 後: 量子化して線の点を足す
/// - 変える: win
fn line_to_point(win: &mut Windows, dc: u32, x: f64, y: f64) {
    push(win, dc, ceil16(x), ceil16(y), PT_LINETO);
}

/// 点から楕円の中心への角度 (度) — 点(θ) = (cx + rx·cosθ, cy - ry·sinθ) の系。
/// # 契約
/// - 前: なし
/// - 拒む: 失敗しない
/// - 後: 点から中心への角度 (度)。半径が 0 なら 0
fn point_angle(cx: f64, cy: f64, rx: f64, ry: f64, x: f64, y: f64) -> f64 {
    if rx == 0.0 || ry == 0.0 {
        return 0.0;
    }
    let nx = (x - cx) / rx;
    let ny = (cy - y) / ry;
    ny.atan2(nx) * 180.0 / std::f64::consts::PI
}

/// 円弧の記録 — Arc/Pie/Chord の共通。kind: 0=arc (開放)、1=pie (中心へ閉じる)、2=chord (弦で閉じる)。
/// # 契約
/// - 前: 記録の途中であること
/// - 拒む: 失敗しない
/// - 後: 円弧をベジェで足す。kind: 0 は弧 (今の位置から線で繋ぐ)・1 は弓形 (弦で閉じる)・2 は扇 (中心へ閉じる)・3 は ArcTo (弧と同じ)
/// - 変える: win
pub(super) fn record_arc_shape(win: &mut Windows, dc: u32, shape: &ArcShape) {
    let (left, top, right, bottom) = shape.bx;
    let (sx, sy) = shape.start;
    let (ex, ey) = shape.end;
    let kind = shape.kind;
    let (left, right) = if left > right { (right, left) } else { (left, right) };
    let (top, bottom) = if top > bottom { (bottom, top) } else { (top, bottom) };
    // 箱と半径方向の点は入力 — 整数の装置に丸めてから装置の空間で生成する
    let (dl, dt, dr, db) = device_box(win, dc, left, top, right, bottom);
    if dr <= dl || db <= dt {
        // 空の箱は何も記録しない (kikizake path arcfix-0: 幅 0 の ellipse は path 0)
        return;
    }
    let (dsx, dsy) = transform_input(win, dc, sx, sy);
    let (dex, dey) = transform_input(win, dc, ex, ey);
    let as_i64 = |v: f64| i64::try_from(super::xform::round_half_up(v - 0.5)).unwrap_or(if v < 0.0 { i64::MIN } else { i64::MAX });
    let counterclockwise = ccw(win, dc);
    // win32k は反時計回りにだけ構築する — 時計回りは径の点を入れ替えて構築し逆順にたどる
    // (upstream の描画が gdiarc.golden で三者一致した規則)
    let (arc_start, arc_end) = if counterclockwise { ((dsx, dsy), (dex, dey)) } else { ((dex, dey), (dsx, dsy)) };
    let geometry = super::arc::arc_geometry_dir(
        "Arc",
        as_i64(dl),
        as_i64(dt),
        as_i64(dr),
        as_i64(db),
        (as_i64(arc_start.0), as_i64(arc_start.1)),
        (as_i64(arc_end.0), as_i64(arc_end.1)),
        !counterclockwise,
    );
    let geometry = match geometry {
        Ok(g) => g,
        Err(_) => return,
    };
    let px = |p: (i64, i64)| (p.0 as f64 / 16.0, p.1 as f64 / 16.0);
    // 制御点の列をベジェの区間にほぐす (3n+1 点)。時計回りは逆順に制御点を入れ替える
    let controls = &geometry.controls;
    if controls.len() < 2 {
        return;
    }
    let mut chain: Vec<((i64, i64), u8)> = Vec::new();
    if counterclockwise {
        for seg in controls.windows(4).step_by(3) {
            if seg.len() == 4 {
                chain.push((seg[1], PT_BEZIERTO));
                chain.push((seg[2], PT_BEZIERTO));
                chain.push((seg[3], PT_BEZIERTO));
            }
        }
    } else {
        // 逆順 — 終点から始点へ。各区間の制御点 2 つを入れ替える
        let n = controls.len();
        let mut end = n - 1;
        while end >= 3 {
            let c1 = controls[end - 2];
            let c2 = controls[end - 1];
            chain.push((c2, PT_BEZIERTO));
            chain.push((c1, PT_BEZIERTO));
            chain.push((controls[end - 3], PT_BEZIERTO));
            end -= 3;
        }
    }
    if chain.is_empty() {
        return;
    }
    // 弧の始点 — 反時計回りは最初の制御点・時計回りは最後の制御点
    let start_pt = if counterclockwise { controls[0] } else { controls[controls.len() - 1] };
    let (sx0, sy0) = px(start_pt);
    // Arc では今の位置から線で繋ぐ — パスが空なら moveto。
    // ArcTo (種類 3) は必ず現在位置で始めて弧の始点まで線を引く (kikizake path arcpath-3:
    // 空のパスは (0,0) への moveto で始まり、弧の始点への線が入ってからベジェが続く)
    let empty = win.gdi.dc_ref(Hgdi(dc)).is_none_or(|state| state.path.as_ref().is_none_or(|path| path.points.is_empty()));
    if kind == 3 {
        if empty {
            // 現在位置は論理の座標で追跡されている — 装置に変換して moveto
            let pos = win.gdi.dc_ref(Hgdi(dc)).map(|state| state.attributes.position).unwrap_or([0, 0]);
            let (px0, py0) = transform_input(win, dc, pos[0], pos[1]);
            push(win, dc, px0, py0, PT_MOVETO);
        }
        push(win, dc, sx0, sy0, PT_LINETO);
    } else if empty || kind != 0 {
        push(win, dc, sx0, sy0, PT_MOVETO);
    } else {
        push(win, dc, sx0, sy0, PT_LINETO);
    }
    for &(p, kind2) in &chain {
        let (x, y) = px(p);
        push(win, dc, x, y, kind2);
    }
    if kind == 2 {
        // pie (種類 2) — 中心への線と閉じ
        let (ccx, ccy) = px(geometry.center);
        push(win, dc, ccx, ccy, PT_LINETO | PT_CLOSEFIGURE);
    } else if kind == 1 {
        // chord (種類 1) — 始点へ閉じる (close フラグだけ)
        if let Some(state) = win.gdi.dc_state_mut(Hgdi(dc)) {
            if let Some(path) = state.path.as_mut() {
                if !path.points.is_empty() {
                    let last = path.points.len() - 1;
                    path.points[last].2 |= PT_CLOSEFIGURE;
                }
            }
        }
    }
}

/// ゲストの点の列 (x, y の i32 対) を読む。
/// # 契約
/// - 前: なし
/// - 拒む: 読めなければ `End`
/// - 後: 点の列。0 個か読めなければ空。100 万を超える数も空 (巨大な読み出しを避ける)
/// - 変える: env
/// - 失敗: 変えうる env — 読む途中で止まる
fn read_guest_points(win: &mut Windows, env: &mut Env<'_>, points: u32, count: u32) -> Result<Vec<(i32, i32)>, End> {
    use super::api::read_guest;
    let n = usize::try_from(count).unwrap_or(0);
    if n == 0 || n > 1_000_000 {
        return Ok(Vec::new());
    }
    let Some(buf) = read_guest(win, env, points, n.saturating_mul(8))? else {
        return Ok(Vec::new());
    };
    let mut out = Vec::new();
    for i in 0..n {
        let x = i32::from_le_bytes([buf[i * 8], buf[i * 8 + 1], buf[i * 8 + 2], buf[i * 8 + 3]]);
        let y = i32::from_le_bytes([buf[i * 8 + 4], buf[i * 8 + 5], buf[i * 8 + 6], buf[i * 8 + 7]]);
        out.push((x, y));
    }
    Ok(out)
}

/// 折れ線/多角形の記録 — ゲストの点の列を読んで変換して足す。close なら最後に閉じる。
/// # 契約
/// - 前: 記録の途中であること
/// - 拒む: 読めなければ `End`
/// - 後: 点の列を読んで変換して足す。close なら最後に閉じる印
/// - 変える: env, win
/// - 失敗: 変えうる env — 読む途中で止まる
pub(super) fn record_polyline(win: &mut Windows, env: &mut Env<'_>, dc: u32, points: u32, count: u32, close: bool) -> Result<(), End> {
    let pts = read_guest_points(win, env, points, count)?;
    let mut added = 0usize;
    for (i, (x, y)) in pts.iter().enumerate() {
        let (tx, ty) = transform_input(win, dc, *x, *y);
        // 最初の点は常に moveto — Polyline/Polygon の呼び出しごとに新しい図を始める (random-1)
        let kind = if i == 0 { PT_MOVETO } else { PT_LINETO };
        push(win, dc, tx, ty, kind);
        added += 1;
    }
    if close && added > 0 {
        if let Some(state) = win.gdi.dc_state_mut(Hgdi(dc)) {
            if let Some(path) = state.path.as_mut() {
                let last = path.points.len() - 1;
                path.points[last].2 |= PT_CLOSEFIGURE;
            }
        }
    }
    Ok(())
}

/// ベジェの記録 — 3 つずつ制御点 2 つと終点。最初の点は今の位置 (パスが空なら moveto)。
/// # 契約
/// - 前: 記録の途中であること
/// - 拒む: 読めなければ `End`
/// - 後: ベジェの列を読んで変換して足す (先頭の点は今の位置として重複して足さない)
/// - 変える: env, win
/// - 失敗: 変えうる env — 読む途中で止まる
pub(super) fn record_polybezier(win: &mut Windows, env: &mut Env<'_>, dc: u32, points: u32, count: u32) -> Result<(), End> {
    let pts = read_guest_points(win, env, points, count)?;
    let first_new = win.gdi.dc_ref(Hgdi(dc)).and_then(|state| state.path.as_ref().map(|path| path.points.len())).unwrap_or(0);
    for (i, (x, y)) in pts.iter().enumerate() {
        let (tx, ty) = transform_input(win, dc, *x, *y);
        // 先頭の点はアンカーで記録しない (shape-13) — パスが空なら moveto として足す
        if i == 0 {
            if first_new == 0 {
                push(win, dc, tx, ty, PT_MOVETO);
            }
            continue;
        }
        push(win, dc, tx, ty, PT_BEZIERTO);
    }
    Ok(())
}

/// PolylineTo/PolyBezierTo の記録 — 点は全て終点側 (アンカーは今の位置)。
/// # 契約
/// - 前: 記録の途中であること
/// - 拒む: 読めなければ `End`
/// - 後: 点の列を読んで変換して足し、今の位置から記録を始める
/// - 変える: env, win
/// - 失敗: 変えうる env — 読む途中で止まる
pub(super) fn record_polyto(win: &mut Windows, env: &mut Env<'_>, dc: u32, points: u32, count: u32, bezier: bool) -> Result<(), End> {
    let pts = read_guest_points(win, env, points, count)?;
    // 点は全て終点側 (LINETO/BEZIERTO) — アンカーは今の位置。記録が空で保留の移動も無ければ
    // 位置の MOVETO を先に足す (LineTo と同じ — kikizake shape-14/15: moveto の後では点は全て終点側)
    let needs_anchor = win.gdi.dc_ref(Hgdi(dc)).is_none_or(|state| {
        state.path.as_ref().is_none_or(|path| path.points.is_empty() && path.pending_move.is_none())
    });
    if needs_anchor {
        let (px, py) = {
            let Some(state) = win.gdi.dc_ref(Hgdi(dc)) else { return Ok(()) };
            (state.attributes.position[0], state.attributes.position[1])
        };
        let (tx, ty) = transform_input(win, dc, px, py);
        push(win, dc, tx, ty, PT_MOVETO);
    }
    for (x, y) in pts.iter() {
        let (tx, ty) = transform_input(win, dc, *x, *y);
        push(win, dc, tx, ty, if bezier { PT_BEZIERTO } else { PT_LINETO });
    }
    Ok(())
}
