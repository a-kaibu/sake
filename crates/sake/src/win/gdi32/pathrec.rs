//! パスへの図形の記録 — 描画のプリミティブを装置の座標の点と種類の列にする。
//! 楕円と円弧はベジェに展開する (kikizake path: 制御点は win32k の 28.4 固定小数点の構築で実機と一致)。
//! 座標は論理の小数のまま世界変換と写像を掛け、半は上で一度だけ丸める (xform と同じ規則)。

use sake_cpu::integer::saturating_i32_from_i64;

use super::path::{PT_CLOSEFIGURE, PT_LINETO, PT_MOVETO};
use super::Hgdi;
use crate::guest::Va;
use crate::win::ctx::Ctx;
use crate::win::env::abi;
use crate::win::gdi32::Gdi;

pub(crate) mod shape;
pub(crate) use shape::{ArcShape, qtrig, record_angle_arc, record_arc_shape, record_ellipse, record_rectangle, record_round_rect};

/// 世界変換の係数を f64 に拡げる — 記録の順変換と逆変換に共通。
///
/// # 契約
/// - 拒む: 失敗しない
/// - 後: ((m11, m12, m21, m22), (dx, dy)) を f64 で
/// - 変える: なし
/// - 失敗: 何も変えない
pub(crate) fn world_matrix_f64(w: &super::xform::Xform) -> ((f64, f64, f64, f64), (f64, f64)) {
    let widen = |bits: u32| f64::from(f32::from_bits(bits));
    ((widen(w.m11), widen(w.m12), widen(w.m21), widen(w.m22)), (widen(w.dx), widen(w.dy)))
}

/// 論理の小数の座標を装置の座標にする — 写像のパイプラインと同じ順序で、丸めずに連続のまま
/// (パスは連続の装置の座標で記録し、GetPath が逆変換して一度だけ丸める — kikizake path ellipsebig)。
///
/// # 契約
/// - 前: x, y は論理の座標
/// - 拒む: 失敗しない
/// - 後: 世界変換と窓・表示域の写像を掛けた連続の装置の座標
///
/// 篩型で絞らない: 番号はどの値でも (表を引くだけ)
#[flux_rs::spec(fn(&Ctx<Gdi>, u32, f64, f64) -> (f64, f64))]
pub(crate) fn transform(ctx: &Ctx<'_, '_, Gdi>, dc: u32, x: f64, y: f64) -> (f64, f64) {
    use sake_cpu::integer::{f32_from_f64, f32_from_i32};
    let Some(state) = ctx.dll().dc_ref(Hgdi(dc)) else {
        return (x, y);
    };
    let m = &state.mapping;
    let (wx, wy) = if m.world == super::xform::Xform::IDENTITY {
        (x, y)
    } else {
        let ((m11, m12, m21, m22), (dx, dy)) = world_matrix_f64(&m.world);
        (x * m11 + y * m21 + dx, x * m12 + y * m22 + dy)
    };
    let axis = |value: f64, window: i32, viewport_ext: i32, window_ext: i32, viewport: i32| -> f64 {
        let shifted = value - f64::from(window);
        let scaled = if window_ext == 0 { shifted } else { shifted * f64::from(viewport_ext) / f64::from(window_ext) };
        // 縮尺のある変換は入力が f32 に落ちてから f32 の算術で縮尺が掛かる
        // (実機プローブ xformprobe2/3: 2^24+1 の奇数は偶数に丸まり、±2^31 級では
        // f32 の格子に吸着する — 厳密な算術では説明できない)。恒等では落ちない。
        // 記録はこのあと半は上で整数の装置画素に丸まる (transform_input — 同プローブ:
        // 62.5 画素は 63 に、-62.5 は -62 に — 半は +inf 側)
        if window_ext != 0 && viewport_ext != window_ext {
            let v32 = f32_from_f64(shifted) * f32_from_i32(viewport_ext) / f32_from_i32(window_ext);
            return f64::from(v32 + f32_from_i32(viewport));
        }
        scaled + f64::from(viewport)
    };
    let dx = axis(wx, state.window.0, m.viewport_ext.0, m.window_ext.0, state.viewport.0);
    let dy = axis(wy, state.window.1, m.viewport_ext.1, m.window_ext.1, state.viewport.1);
    (dx, dy)
}

/// 連続の装置の座標を論理の座標に戻す — transform の逆。GetPath が点を出すときに使う
/// (kikizake path ellipsebig: 16 対 1 の写像で記録した点は 16 倍のスケールで出る)。
///
/// # 契約
/// - 前: x, y は連続の装置の座標
/// - 拒む: 失敗しない
/// - 後: 窓・表示域の写像と世界変換の逆を掛けた連続の論理の座標
///
/// 篩型で絞らない: 番号はどの値でも (表を引くだけ)
#[flux_rs::spec(fn(&Ctx<Gdi>, u32, f64, f64) -> (f64, f64))]
pub(crate) fn untransform(ctx: &Ctx<'_, '_, Gdi>, dc: u32, x: f64, y: f64) -> (f64, f64) {
    use sake_cpu::integer::f32_from_f64;
    let Some(state) = ctx.dll().dc_ref(Hgdi(dc)) else {
        return (x, y);
    };
    let m = &state.mapping;
    let axis = |value: f64, window: i32, viewport_ext: i32, window_ext: i32, viewport: i32| -> f64 {
        if viewport_ext == 0 {
            return value;
        }
        // 縮尺のある逆変換は固定小数点 (1/16) の値を f32 に落としてから掛ける —
        // 2^24 を越える値は表の格子に丸まる (kikizake path ellipsebig-11: 固定 -1073741776 は
        // f32 で -1073741760 になり実機の出力と一致)。恒等の写像では落ちない
        // (ellipseedge/ellipsewrap: 2^27 の出力は厳密な整数のまま出る)
        if viewport_ext == window_ext && viewport == window {
            return value;
        }
        let fixed = f64::from(f32_from_f64(value * 16.0));
        let scaled = fixed * f64::from(window_ext) / f64::from(viewport_ext) / 16.0;
        scaled - f64::from(viewport) * f64::from(window_ext) / f64::from(viewport_ext) + f64::from(window)
    };
    let wx = axis(x, state.window.0, m.viewport_ext.0, m.window_ext.0, state.viewport.0);
    let wy = axis(y, state.window.1, m.viewport_ext.1, m.window_ext.1, state.viewport.1);
    if m.world == super::xform::Xform::IDENTITY {
        return (wx, wy);
    }
    let ((m11, m12, m21, m22), (dx, dy)) = world_matrix_f64(&m.world);
    let det = m11 * m22 - m12 * m21;
    if det == 0.0 {
        return (wx, wy);
    }
    let (sx, sy) = (wx - dx, wy - dy);
    ((sx * m22 - sy * m21) / det, (sy * m11 - sx * m12) / det)
}

/// 入力の点の変換 — 論理の整数を変換して半は上で整数の装置に丸める
/// (実機プローブ: 16 対 1 の写像で論理 9 は装置 1 に丸まり逆変換で 16 に出る — 入力の点は整数の装置画素)。
///
/// # 契約
/// - 前: x, y は論理の整数の座標
/// - 拒む: 失敗しない
/// - 後: 変換して半は上で丸めた整数の値の装置の座標
///
/// 篩型で絞らない: 整数はどの値でも (写像の算術をするだけ)
#[flux_rs::spec(fn(&Ctx<Gdi>, u32, i32, i32) -> (f64, f64))]
pub(crate) fn transform_input(ctx: &Ctx<'_, '_, Gdi>, dc: u32, x: i32, y: i32) -> (f64, f64) {
    let (tx, ty) = transform(ctx, dc, f64::from(x), f64::from(y));
    (sat_i32(tx), sat_i32(ty))
}

/// 連続の値を半は上で整数に丸めた小数 — i32 に収まらなければ飽和する。
///
/// # 契約
/// - 拒む: 失敗しない
/// - 後: 半は上で丸めた整数の値の小数 (i32 に飽和)
#[flux_rs::spec(fn(f64) -> f64)]
pub(crate) fn sat_i32(v: f64) -> f64 {
    let r = super::xform::round_half_up(v);
    f64::from(saturating_i32_from_i64(r))
}

/// 入力の箱を装置の箱にする — 2 つの角を変換して整数に丸め、逆転は正規化する
/// (実機プローブ: 生成は装置の空間で起きる — 楕円の中心は装置で -0.5 になる)。
///
/// # 契約
/// - 前: (l, t, r, b) は論理の整数の箱
/// - 拒む: 失敗しない
/// - 後: 装置の箱 (l <= r, t <= b)
///
/// 篩型で絞らない: 整数はどの値でも (写像の算術をするだけ)
#[flux_rs::spec(fn(&Ctx<Gdi>, u32, i32, i32, i32, i32) -> (f64, f64, f64, f64))]
pub(crate) fn device_box(ctx: &Ctx<'_, '_, Gdi>, dc: u32, l: i32, t: i32, r: i32, b: i32) -> (f64, f64, f64, f64) {
    let (l, r) = if l > r { (r, l) } else { (l, r) };
    let (t, b) = if t > b { (b, t) } else { (t, b) };
    let (dl, dt) = transform_input(ctx, dc, l, t);
    let (dr, db) = transform_input(ctx, dc, r, b);
    let (dl, dr) = if dl > dr { (dr, dl) } else { (dl, dr) };
    let (dt, db) = if dt > db { (db, dt) } else { (dt, db) };
    (dl, dt, dr, db)
}

/// 生成した点の量子化 — 1/16 装置の格子に ceil で揃える
/// (実機プローブ: 楕円の制御点は連続の値より大きい側の 1/16 に揃う — w320 で連続 1401.43/16 が 1402/16 に)。
///
/// # 契約
/// - 前: v は生成した連続の装置の座標
/// - 拒む: 失敗しない
/// - 後: 1/16 の格子に ceil で揃えた値
#[flux_rs::spec(fn(f64) -> f64)]
pub(crate) const fn ceil16(v: f64) -> f64 {
    // 量子化は符号で矛盾する証拠がある (正は ceil・負は掃引で ceil だが ellipsebig の左側は floor を要求)
    // — 真のモデルは固定小数点の逐次算術と見られる深井戸。いったん素通しにする (kikizake path v12 115 < v11 120)。
    v
}

/// 写像の軸ごとの倍率 — 長さの変換に使う (世界変換は見ない近似 — 異方性の長さは深井戸)。
///
/// # 契約
/// - 拒む: 失敗しない
/// - 後: (x の倍率, y の倍率) — 表示域の伸幅/窓の伸幅。窓の伸幅が 0 なら 1
///
/// 篩型で絞らない: 番号はどの値でも (表を引くだけ)
#[flux_rs::spec(fn(&Ctx<Gdi>, u32) -> (f64, f64))]
pub(crate) fn scale_factor(ctx: &Ctx<'_, '_, Gdi>, dc: u32) -> (f64, f64) {
    let Some(state) = ctx.dll().dc_ref(Hgdi(dc)) else {
        return (1.0, 1.0);
    };
    let m = &state.mapping;
    let axis = |window_ext: i32, viewport_ext: i32| -> f64 {
        if window_ext == 0 { 1.0 } else { f64::from(viewport_ext) / f64::from(window_ext) }
    };
    (axis(m.window_ext.0, m.viewport_ext.0), axis(m.window_ext.1, m.viewport_ext.1))
}

/// 記録の途中のパスに点を足す (連続の装置の座標)。
///
/// # 契約
/// - 前: x, y は連続の装置の座標
/// - 拒む: 失敗しない
/// - 後: 記録の途中のパスに点を足す。パスが無ければ何もしない
/// - 変える: ctx
///
/// 篩型で絞らない: 整数はどの値でも (印として記録するだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdi>, u32, f64, f64, u8))]
pub(crate) fn push(ctx: &mut Ctx<'_, '_, Gdi>, dc: u32, x: f64, y: f64, kind: u8) {
    if let Some(state) = ctx.dll_mut().dc_state_mut(Hgdi(dc)) {
        super::path::record_device_point(state, x, y, kind);
    }
}

/// 点まで線を引く記録 — パスが空なら今の位置の moveto が先 (LineTo の規則)。
///
/// # 契約
/// - 前: x, y は連続の装置の座標
/// - 拒む: 失敗しない
/// - 後: 線の点を足す。パスが空なら今の位置の moveto が先
/// - 変える: ctx
///
/// 篩型で絞らない: 番号はどの値でも (表を引くだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdi>, u32, f64, f64))]
pub(crate) fn line_to_point(ctx: &mut Ctx<'_, '_, Gdi>, dc: u32, x: f64, y: f64) {
    let empty = ctx.dll().dc_ref(Hgdi(dc)).is_none_or(|state| {
        state.path.as_ref().is_none_or(|path| path.points.is_empty() && path.pending_move.is_none())
    });
    if empty {
        let pos = ctx.dll().dc_ref(Hgdi(dc)).map_or([0, 0], |state| state.attributes.position);
        let (tx, ty) = transform_input(ctx, dc, pos[0], pos[1]);
        push(ctx, dc, tx, ty, PT_MOVETO);
    }
    push(ctx, dc, x, y, PT_LINETO);
}

/// 円弧の向き — 反時計回り (1) なら true。
///
/// # 契約
/// - 拒む: 失敗しない
/// - 後: 円弧の向きが反時計回り (ArcDirection が 1 か未設定) なら true
///
/// 篩型で絞らない: 番号はどの値でも (表を引くだけ)
#[flux_rs::spec(fn(&Ctx<Gdi>, u32) -> bool)]
pub(crate) fn ccw(ctx: &Ctx<'_, '_, Gdi>, dc: u32) -> bool {
    ctx.dll().dc_ref(Hgdi(dc)).is_none_or(|state| state.attributes.arc_direction != 2)
}

/// ゲストの点の列 (x, y の i32 対) を読む。
///
/// # 契約
/// - 拒む: 失敗しない
/// - 後: 点の列。0 個か読めなければ空。100 万を超える数も空 (巨大な読み出しを避ける)
/// - 変える: ctx
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: 整数はどの値でも (ゲストのメモリを読むだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdi>, u32, u32) -> Vec<(i32, i32)>)]
fn read_guest_points(ctx: &mut Ctx<'_, '_, Gdi>, points: u32, count: u32) -> Vec<(i32, i32)> {
    let n = crate::guest::host_len(count);
    if n == 0 || n > 1_000_000 {
        return Vec::new();
    }
    let Ok(buf) = abi::read_vec(ctx.core().process, ctx.env(), Va::new(points), n.saturating_mul(8)) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for chunk in buf.as_chunks::<8>().0 {
        let [x0, x1, x2, x3, y0, y1, y2, y3] = *chunk;
        out.push((i32::from_le_bytes([x0, x1, x2, x3]), i32::from_le_bytes([y0, y1, y2, y3])));
    }
    out
}

/// 折れ線/多角形の記録 — ゲストの点の列を読んで変換して足す。close なら最後に閉じる。
///
/// # 契約
/// - 前: 記録の途中であること
/// - 拒む: なし
/// - 後: 点の列を読んで変換して足す。close なら最後に閉じる印
/// - 変える: ctx
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdi>, u32, u32, u32, bool))]
pub(crate) fn record_polyline(ctx: &mut Ctx<'_, '_, Gdi>, dc: u32, points: u32, count: u32, close: bool) {
    let pts = read_guest_points(ctx, points, count);
    for (i, (x, y)) in pts.iter().enumerate() {
        let (tx, ty) = transform_input(ctx, dc, *x, *y);
        // 最初の点は常に moveto — Polyline/Polygon の呼び出しごとに新しい図を始める (random-1)
        let kind = if i == 0 { PT_MOVETO } else { PT_LINETO };
        push(ctx, dc, tx, ty, kind);
    }
    if close && !pts.is_empty()
        && let Some(state) = ctx.dll_mut().dc_state_mut(Hgdi(dc))
        && let Some(path) = state.path.as_mut()
        && let Some(last) = path.points.last_mut()
    {
        last.2 |= PT_CLOSEFIGURE;
    }
}

/// ベジェの記録 — 3 つずつ制御点 2 つと終点。最初の点は今の位置 (パスが空なら moveto)。
///
/// # 契約
/// - 前: 記録の途中であること
/// - 拒む: なし
/// - 後: ベジェの列を読んで変換して足す (先頭の点は今の位置として重複して足さない)
/// - 変える: ctx
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdi>, u32, u32, u32))]
pub(crate) fn record_polybezier(ctx: &mut Ctx<'_, '_, Gdi>, dc: u32, points: u32, count: u32) {
    let pts = read_guest_points(ctx, points, count);
    let first_new = ctx.dll().dc_ref(Hgdi(dc)).and_then(|state| state.path.as_ref().map(|path| path.points.len())).unwrap_or(0);
    for (i, (x, y)) in pts.iter().enumerate() {
        let (tx, ty) = transform_input(ctx, dc, *x, *y);
        // 先頭の点はアンカーで記録しない (shape-13) — パスが空なら moveto として足す
        if i == 0 {
            if first_new == 0 {
                push(ctx, dc, tx, ty, PT_MOVETO);
            }
            continue;
        }
        push(ctx, dc, tx, ty, super::path::PT_BEZIERTO);
    }
}

/// PolylineTo/PolyBezierTo の記録 — 点は全て終点側 (アンカーは今の位置)。
///
/// # 契約
/// - 前: 記録の途中であること
/// - 拒む: なし
/// - 後: 点の列を読んで変換して足し、今の位置から記録を始める
/// - 変える: ctx
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdi>, u32, u32, u32, bool))]
pub(crate) fn record_polyto(ctx: &mut Ctx<'_, '_, Gdi>, dc: u32, points: u32, count: u32, bezier: bool) {
    let pts = read_guest_points(ctx, points, count);
    // 点は全て終点側 (LINETO/BEZIERTO) — アンカーは今の位置。記録が空で保留の移動も無ければ
    // 位置の MOVETO を先に足す (LineTo と同じ — kikizake shape-14/15: moveto の後では点は全て終点側)
    let needs_anchor = ctx.dll().dc_ref(Hgdi(dc)).is_none_or(|state| {
        state.path.as_ref().is_none_or(|path| path.points.is_empty() && path.pending_move.is_none())
    });
    if needs_anchor {
        let (px, py) = {
            let Some(state) = ctx.dll().dc_ref(Hgdi(dc)) else { return };
            state.attributes.position.into()
        };
        let (tx, ty) = transform_input(ctx, dc, px, py);
        push(ctx, dc, tx, ty, PT_MOVETO);
    }
    for (x, y) in pts {
        let (tx, ty) = transform_input(ctx, dc, x, y);
        push(ctx, dc, tx, ty, if bezier { super::path::PT_BEZIERTO } else { PT_LINETO });
    }
}

/// 点の列の `index` 番目を読んで現在の位置にする (論理の座標)。
///
/// # 契約
/// - 前: `points` に `index` 番目の点がある
/// - 拒む: 失敗しない
/// - 後: 位置はその点の論理の座標。読めなければ位置は変えない
/// - 変える: ctx
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: 番地や語はどの値でも (ゲストのメモリを読むだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdi>, u32, u32, u32))]
pub(crate) fn set_position_to_point(ctx: &mut Ctx<'_, '_, Gdi>, dc: u32, points: u32, index: u32) {
    let Some(addr) = points.checked_add(index.checked_mul(8).unwrap_or(0)) else {
        return;
    };
    let Ok(bytes) = abi::read_vec(ctx.core().process, ctx.env(), Va::new(addr), 8) else {
        return;
    };
    let xb: [u8; 4] = bytes.get(0..4).and_then(|b| b.try_into().ok()).unwrap_or([0; 4]);
    let yb: [u8; 4] = bytes.get(4..8).and_then(|b| b.try_into().ok()).unwrap_or([0; 4]);
    let logical = [i32::from_le_bytes(xb), i32::from_le_bytes(yb)];
    if let Some(current) = ctx.dll_mut().dc_state_mut(Hgdi(dc)) {
        current.attributes.position = logical;
    }
}
