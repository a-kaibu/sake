//! ベジエ曲線: 前進差分 (HFD) による平らな線への分割と PolyBezier。
use crate::win::division::floor_div;

use crate::win::cases::Gdi32Case;
use super::*;
use crate::win::ctx::Ctx;
use crate::win::gdi32::Gdi;

pub(super) const BEZIER_INITIAL_SHIFT: u32 = 10;
pub(super) const BEZIER_ADDITIONAL_SHIFT: u32 = 3;
pub(super) const BEZIER_SHIFT: u32 = BEZIER_INITIAL_SHIFT + BEZIER_ADDITIONAL_SHIFT;
pub(super) const BEZIER_ROUND: i128 = 1 << (BEZIER_SHIFT - 1);
pub(super) const BEZIER_TEST_INITIAL: i128 = 6 * 0x2aa0;
pub(super) const BEZIER_TEST: i128 = BEZIER_TEST_INITIAL << BEZIER_ADDITIONAL_SHIFT;
pub(super) const BEZIER_MAX_SIZE: i128 = 0x4000 + 16;

#[derive(Clone, Copy)]
pub(super) struct BezierBasis {
    e0: i128,
    e1: i128,
    e2: i128,
    e3: i128,
}

impl BezierBasis {
    /// ベジェの forward differencing の係数を作る。
    ///
    /// # 契約
    /// - 前: p は 28.4 の座標を初期の精度へ写す前の 4 点分
    /// - 拒む: 失敗しない
    /// - 後: 最初の係数
    /// - 変える: なし
    /// - 失敗: 何も変えない
    ///
    /// 篩型で絞らない: 整数を受け取らず返さない
    #[flux_rs::spec(fn([i128; 4]) -> BezierBasis)]
    const fn new(p: [i128; 4]) -> Self {
        BezierBasis {
            e0: p[0] << BEZIER_INITIAL_SHIFT,
            e1: p[3].saturating_sub(p[0]) << BEZIER_INITIAL_SHIFT,
            e2: p[1].saturating_sub(p[2].saturating_mul(2)).saturating_add(p[3]).saturating_mul(6) << BEZIER_INITIAL_SHIFT,
            e3: p[0].saturating_sub(p[1].saturating_mul(2)).saturating_add(p[2]).saturating_mul(6) << BEZIER_INITIAL_SHIFT,
        }
    }
    /// 曲線の弦からのずれの係数の大きさを返す。
    ///
    /// # 契約
    /// - 拒む: 失敗しない
    /// - 後: 2 つの誤差係数の大きい方
    /// - 変える: なし
    /// - 失敗: 何も変えない
    ///
    /// 篩型で絞らない: 整数を受け取らず返さない
    #[flux_rs::spec(fn(&Self) -> i128)]
    fn error(&self) -> i128 {
        self.e2.abs().max(self.e3.abs())
    }
    /// 倍の歩みへ戻したときの誤差係数の大きさを返す。
    ///
    /// # 契約
    /// - 拒む: 失敗しない
    /// - 後: 親の誤差係数の大きさ
    /// - 変える: なし
    /// - 失敗: 何も変えない
    ///
    /// 篩型で絞らない: 整数を受け取らず返さない
    #[flux_rs::spec(fn(&Self) -> i128)]
    fn parent_error_by4(&self) -> i128 {
        self.e3.abs().max(self.e2.saturating_mul(2).saturating_sub(self.e3).abs())
    }
    /// 現在の係数の丸めた 28.4 の座標を返す。
    ///
    /// # 契約
    /// - 拒む: 失敗しない
    /// - 後: 丸めた座標
    /// - 変える: なし
    /// - 失敗: 何も変えない
    ///
    /// 篩型で絞らない: 整数を受け取らず返さない
    #[flux_rs::spec(fn(&Self) -> i128)]
    const fn value(&self) -> i128 {
        self.e0.saturating_add(BEZIER_ROUND) >> BEZIER_SHIFT
    }
    /// 初期の誤差が収まるまで歩みを半分にする。
    ///
    /// # 契約
    /// - 前: shift は現在の細かさ
    /// - 拒む: 失敗しない
    /// - 後: 係数は半分の歩みのもの
    /// - 変える: self
    /// - 失敗: 何も変えない
    ///
    /// 篩型で絞らない: 番号や語はどの値でも (表を引くか写すだけ)
    #[flux_rs::spec(fn(&mut Self, u32))]
    const fn lazy_halve(&mut self, shift: u32) {
        self.e2 = self.e2.saturating_add(self.e3) >> 1;
        self.e1 = self.e1.saturating_sub(self.e2 >> shift) >> 1;
    }
    /// 係数を走査する精度へそろえる。
    ///
    /// # 契約
    /// - 前: shift は lazy_halve で決めた細かさ
    /// - 拒む: 失敗しない
    /// - 後: 係数は走査する精度のもの
    /// - 変える: self
    /// - 失敗: 何も変えない
    ///
    /// 篩型で絞らない: 番号や語はどの値でも (表を引くか写すだけ)
    #[flux_rs::spec(fn(&mut Self, u32))]
    const fn steady(&mut self, shift: u32) {
        self.e0 <<= BEZIER_ADDITIONAL_SHIFT;
        self.e1 <<= BEZIER_ADDITIONAL_SHIFT;
        if shift < BEZIER_ADDITIONAL_SHIFT {
            self.e2 <<= BEZIER_ADDITIONAL_SHIFT.saturating_sub(shift);
            self.e3 <<= BEZIER_ADDITIONAL_SHIFT.saturating_sub(shift);
        } else {
            self.e2 >>= shift.saturating_sub(BEZIER_ADDITIONAL_SHIFT);
            self.e3 >>= shift.saturating_sub(BEZIER_ADDITIONAL_SHIFT);
        }
    }
    /// 走査中の歩みを半分にする。
    ///
    /// # 契約
    /// - 拒む: 失敗しない
    /// - 後: 係数は半分の歩みのもの
    /// - 変える: self
    /// - 失敗: 何も変えない
    #[flux_rs::spec(fn(&mut Self))]
    const fn halve(&mut self) {
        self.e2 = self.e2.saturating_add(self.e3) >> 3;
        self.e1 = self.e1.saturating_sub(self.e2) >> 1;
        self.e3 >>= 2;
    }
    /// 走査中の歩みを倍にする。
    ///
    /// # 契約
    /// - 拒む: 失敗しない
    /// - 後: 係数は倍の歩みのもの
    /// - 変える: self
    /// - 失敗: 何も変えない
    #[flux_rs::spec(fn(&mut Self))]
    const fn double(&mut self) {
        self.e1 = self.e1.saturating_add(self.e1).saturating_add(self.e2);
        self.e3 <<= 2;
        self.e2 = (self.e2 << 3).saturating_sub(self.e3);
    }
    /// forward differencing を 1 歩進める。
    ///
    /// # 契約
    /// - 拒む: 失敗しない
    /// - 後: 係数は次の点のもの
    /// - 変える: self
    /// - 失敗: 何も変えない
    #[flux_rs::spec(fn(&mut Self))]
    const fn step(&mut self) {
        self.e0 = self.e0.saturating_add(self.e1);
        let t = self.e2;
        self.e1 = self.e1.saturating_add(t);
        self.e2 = self.e2.saturating_add(t.saturating_sub(self.e3));
        self.e3 = t;
    }
}

/// つながった 3 次のベジェの列 (最初の点のあとに制御点 2 つと終点の組が続く) を折れ線にする。
///
/// # 契約
/// - 前: 点は 28.4 固定小数点
/// - 拒む: `bezier_flatten_hfd` の拒むものは `End`
/// - 後: 最初の点と、各ベジェの最初の点の次から終点までの点をつないだ列。組にならない残りの点は使わない。
///   空の列なら空
/// - 変える: なし
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: 切れ端はどの長さでも (読み書きするだけ)
#[flux_rs::spec(fn(&str, &[(i64, i64)]) -> Result<Vec<(i64, i64)>, End>)]
pub(in crate::win::gdi32) fn flatten_polybezier(api: &'static str, controls: &[(i64, i64)]) -> Result<Vec<(i64, i64)>, End> {
    let Some((&first, rest)) = controls.split_first() else {
        return Ok(Vec::new());
    };
    let mut out = vec![first];
    let mut start = first;
    for &[c1, c2, end] in rest.as_chunks::<3>().0 {
        out.extend(bezier_flatten_hfd(api, [start, c1, c2, end])?);
        start = end;
    }
    Ok(out)
}

/// 3 次のベジェを GDI の 32 ビットの hybrid forward differencing で 28.4 固定小数点の折れ線にする。
///
/// # 契約
/// - 前: 制御点は 28.4 固定小数点の 4 つ
/// - 拒む: 32 ビットの平坦化器の届かない大きさは `End`
/// - 後: 最初の点の次から終点までの 28.4 の点の列
/// - 変える: なし
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: 切れ端はどの長さでも (読み書きするだけ)
#[flux_rs::spec(fn(&str, [(i64, i64); 4]) -> Result<Vec<(i64, i64)>, End>)]
pub(in crate::win::gdi32) fn bezier_flatten_hfd(api: &'static str, p: [(i64, i64); 4]) -> Result<Vec<(i64, i64)>, End> {
    let left = i128::from(p.iter().map(|q| q.0).min().unwrap_or(0)).saturating_sub(16);
    let top = i128::from(p.iter().map(|q| q.1).min().unwrap_or(0)).saturating_sub(16);
    let px = p.map(|q| i128::from(q.0).saturating_sub(left));
    let py = p.map(|q| i128::from(q.1).saturating_sub(top));
    if px.iter().chain(py.iter()).any(|&v| v >= BEZIER_MAX_SIZE) {
        // 32 ビットの平坦化器の届かない大きさ — 実機は 64 ビットのエンジンに切り替える
        // (win32k の HFD32 の注記)。エンジンの詳細は未解明なので実数の再帰で退く
        // (kikizake path ellipse-outside 家族 — 停止せずに描き切ることが先)。
        let _ = api;
        return Ok(bezier_flatten_fallback(p));
    }
    let mut x = BezierBasis::new(px);
    let mut y = BezierBasis::new(py);
    let mut steps: u128 = 1;
    let mut shift = 0u32;
    while x.error() > BEZIER_TEST_INITIAL << shift || y.error() > BEZIER_TEST_INITIAL << shift {
        shift = shift.checked_add(2).ok_or(state("ベジェの歩み"))?;
        x.lazy_halve(shift);
        y.lazy_halve(shift);
        steps <<= 1;
    }
    x.steady(shift);
    y.steady(shift);
    x.step();
    y.step();
    steps = steps.saturating_sub(1);
    let mut out = Vec::new();
    loop {
        let ox = i64::try_from(x.value().saturating_add(left)).map_err(|_| state("ベジェの座標"))?;
        let oy = i64::try_from(y.value().saturating_add(top)).map_err(|_| state("ベジェの座標"))?;
        out.push((ox, oy));
        if steps == 0 {
            return Ok(out);
        }
        if x.error().max(y.error()) > BEZIER_TEST {
            x.halve();
            y.halve();
            steps <<= 1;
        }
        while steps & 1 == 0 && x.parent_error_by4() <= BEZIER_TEST >> 2 && y.parent_error_by4() <= BEZIER_TEST >> 2 {
            x.double();
            y.double();
            steps >>= 1;
        }
        steps = steps.saturating_sub(1);
        x.step();
        y.step();
    }
}

/// 28.4 固定小数点の化粧線の画素。線が画素の菱形を横切るとき灯し、終点の菱形では灯さない。
///
/// # 契約
/// - 前: 両端は 28.4 固定小数点。画素 (x, y) の中心は (16x, 16y)
/// - 拒む: 座標の計算があふれれば `End`
/// - 後: 始点から終点の手前までの画素の並び (同じ点なら空)
/// - 変える: なし
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: 切れ端はどの長さでも (読み書きするだけ)
#[flux_rs::spec(fn((i64, i64), (i64, i64)) -> Result<Vec<(i64, i64)>, End>)]
pub(super) fn giq_line_spots(a: (i64, i64), b: (i64, i64)) -> Result<Vec<(i64, i64)>, End> {
    let (ax, ay, bx, by) = (i128::from(a.0), i128::from(a.1), i128::from(b.0), i128::from(b.1));
    let (dx, dy) = (bx.saturating_sub(ax), by.saturating_sub(ay));
    if dx == 0 && dy == 0 {
        return Ok(Vec::new());
    }
    let px = |v: i128| floor_div(v, 16);
    // 端点の間の画素に前後の余白 (1 と 2) をつけた範囲。
    let span = |a: i128, b: i128| -> Result<(i64, i64), End> {
        let low = px(a.min(b)).checked_sub(1).ok_or(state("線の範囲"))?;
        let high = px(a.max(b)).checked_add(2).ok_or(state("線の範囲"))?;
        Ok((i64::try_from(low).map_err(|_| state("線の範囲"))?, i64::try_from(high).map_err(|_| state("線の範囲"))?))
    };
    let ((x0, x1), (y0, y1)) = (span(ax, bx)?, span(ay, by)?);
    if dx.abs() == dy.abs() && (if dx == dy { ax.saturating_sub(ay) } else { ax.saturating_add(ay) }).rem_euclid(16) == 8 {
        let (lo, hi) = (ax.min(bx), ax.max(bx));
        let mut out = Vec::new();
        for y in y0..=y1 {
            for x in x0..=x1 {
                let (cx, cy) = (i128::from(x).saturating_mul(16), i128::from(y).saturating_mul(16));
                let (ex0, ex1) = if dx == dy { (cx.saturating_sub(8), cx) } else { (cx, cx.saturating_add(8)) };
                let edge_x = if dx == dy { cx.saturating_sub(8) } else { cx.saturating_add(8) };
                let on_line = dx.saturating_mul(cy.saturating_sub(ay)) == dy.saturating_mul(edge_x.saturating_sub(ax));
                if on_line && lo.max(ex0) <= hi.min(ex1) && !(ex0..=ex1).contains(&bx) {
                    out.push((x, y));
                }
            }
        }
        return Ok(out);
    }
    let on = |x: i128, y: i128| {
        let (ux, uy) = (x.saturating_sub(ax), y.saturating_sub(ay));
        dx.saturating_mul(uy).saturating_sub(dy.saturating_mul(ux)) == 0 && (0..=dx.saturating_mul(dx).saturating_add(dy.saturating_mul(dy))).contains(&ux.saturating_mul(dx).saturating_add(uy.saturating_mul(dy)))
    };
    let inside = |p: (i128, i128), c: (i128, i128)| p.0.saturating_sub(c.0).abs().saturating_add(p.1.saturating_sub(c.1).abs()) < 8 || p == (c.0.saturating_add(8), c.1) || p == (c.0, c.1.saturating_add(8));
    let crosses = |c: (i128, i128)| {
        let (ox, oy) = (ax.saturating_sub(c.0), ay.saturating_sub(c.1));
        let mut ts: Vec<(i128, i128)> = vec![(0, 1), (1, 1)];
        if dx != 0 {
            ts.push(if dx > 0 { (ox.saturating_neg(), dx) } else { (ox, dx.saturating_neg()) });
        }
        if dy != 0 {
            ts.push(if dy > 0 { (oy.saturating_neg(), dy) } else { (oy, dy.saturating_neg()) });
        }
        ts.iter().any(|&(n, d)| (0..=d).contains(&n) && (ox.saturating_mul(d).saturating_add(n.saturating_mul(dx))).abs().saturating_add((oy.saturating_mul(d).saturating_add(n.saturating_mul(dy))).abs()) < d.saturating_mul(8)) || on(c.0.saturating_add(8), c.1) || on(c.0, c.1.saturating_add(8))
    };
    let end = (bx, by);
    let mut out = Vec::new();
    for y in y0..=y1 {
        for x in x0..=x1 {
            let c = (i128::from(x).saturating_mul(16), i128::from(y).saturating_mul(16));
            if crosses(c) && !inside(end, c) {
                out.push((x, y));
            }
        }
    }
    Ok(out)
}

/// 28.4 の折れ線を破線のペンでなぞる。位相は `start` から画素ごとに 1 進み、終わりの位相を返す。
/// 画素の並びは実線と同じ (grid intersect quantization の線) — 灯く画素だけを書き、
/// 消灯の画素は背景の規則に従う。
///
/// # 契約
/// - 前: `points` は 28.4 固定小数点の連なった頂点、ペンは破線
/// - 拒む: 座標の計算か帯の読み書きが失敗すれば `End`
/// - 後: 隣り合う点を破線で書き、終わりの位相を返す
/// - 変える: ctx
/// - 失敗: 変えうる ctx
///
/// 篩型で絞らない: 番地や語はどの値でも (ゲストのメモリを読み書きするだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdi>, &Target, &[(i64, i64)], &PenDraw, u32) -> Result<u32, End>)]
pub(super) fn paint_fixed_chain_dashed(ctx: &mut Ctx<'_, '_, Gdi>, target: &Target, points: &[(i64, i64)], pen: &PenDraw, start: u32) -> Result<u32, End> {
    let mut phase = start;
    for pair in points.windows(2) {
        let (Some(&a), Some(&b)) = (pair.first(), pair.get(1)) else { continue };
        let mut spots = giq_line_spots(a, b)?;
        // 実機: 破線の位相は線の進む向きに沿って進む。giq の列挙は走査線順なので、
        // 線分の向きへの射影で並べ直す (gdidash プローブの弧 — 頂上を右から左へ進む)。
        let (dx, dy) = (b.0.saturating_sub(a.0), b.1.saturating_sub(a.1));
        spots.sort_by_key(|&(x, y)| {
            let (cx, cy) = (x.saturating_mul(16).saturating_sub(a.0), y.saturating_mul(16).saturating_sub(a.1));
            cx.saturating_mul(dx).saturating_add(cy.saturating_mul(dy))
        });
        phase = paint_dashed_spots(ctx, target, &spots, pen, phase)?;
    }
    Ok(phase)
}

/// GDI の PolyBezier・PolyBezierTo の共通部。3 点ごとに区間を進め、分けた折れ線で結ぶ。
///
/// # 契約
/// - 前: spots は装置の座標。use_position なら最初の点は現在の位置
/// - 拒む: ペンの拒むもの、破線のペン、32 ビットの平坦化器を越える曲線、帯を読み書きできなければ `End`
/// - 後: 区間ごとに 28.4 固定小数点で平坦化した折れ線を引く
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 画素を書くために借りる
///
/// 篩型で絞らない: 番地や語はどの値でも (ゲストのメモリを読み書きするだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdi>, &str, &Target, &[(i64, i64)], bool) -> Result<(), End>)]
pub(super) fn draw_bezier(ctx: &mut Ctx<'_, '_, Gdi>, api: &'static str, target: &Target, spots: &[(i64, i64)], use_position: bool) -> Result<(), End> {
    let pen = pen_draw(ctx, api, &target.pixels, &target.dc)?;
    let mut iter = spots.iter();
    let mut cur = if use_position {
        let start = target.dc.attributes.position;
        let (sx, sy) = target.dc.device(start[0], start[1]);
        (sx, sy)
    } else {
        *iter.next().ok_or(state("点の列"))?
    };
    if pen.width > 1 {
        return Err(unsupported(api, Gdi32Case::WidePen));
    }
    if pen.style & 0x0001_0000 != 0 {
        return Err(unsupported(api, Gdi32Case::GeometricPen));
    }
    if !matches!(pen.style, 0 | 5 | 6) {
        return Err(unsupported(api, Gdi32Case::DashedPen));
    }
    while let (Some(&c1), Some(&c2), Some(&end)) = (iter.next(), iter.next(), iter.next()) {
        let mut q = [cur, c1, c2, end];
        for spot in &mut q {
            spot.0 = spot.0.checked_mul(16).ok_or(state("ベジェの座標"))?;
            spot.1 = spot.1.checked_mul(16).ok_or(state("ベジェの座標"))?;
        }
        let flattened = bezier_flatten_hfd(api, q)?;
        let mut prev = q[0];
        for next in flattened {
            for (x, y) in giq_line_spots(prev, next)? {
                if pen.style != 5 {
                    paint_pixel(ctx, target, x, y, pen.color)?;
                }
            }
            prev = next;
        }
        cur = end;
    }
    Ok(())
}

/// GDI の PolyBezier: 3 次のベジェ曲線をペンで引く。現在の位置は使わず動かさない。
///
/// # 契約
/// - 拒む: DC でない、`draw_bezier` の拒むものは `End`
/// - 後: 点の数が 3n+1 でなければ FALSE。そうでなければ 3 点ごとの区間を曲線で結んで TRUE (位置は変えない)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 点の列を読むために借りる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdi>, (u32, u32, u32)) -> Result<Reply, End>)]
pub(in crate::win::gdi32) fn poly_bezier(ctx: &mut Ctx<'_, '_, Gdi>, (dc, points, count): (u32, u32, u32)) -> Result<Reply, End> {
    const API: &str = "PolyBezier";
    if dc == 0 {
        return Ok(Reply::Return(FALSE));
    }
    // 実機は点の数が 3n+1 でなければ FALSE (gdipoly.golden の bez.few・bez.odd)。
    if count < 4 || count.saturating_sub(1) % 3 != 0 {
        return Ok(Reply::Return(FALSE));
    }
    if crate::win::gdi32::path::is_recording(ctx, dc) {
        crate::win::gdi32::pathrec::record_polybezier(ctx, dc, points, count);
        return Ok(Reply::Return(TRUE));
    }
    let target = draw_target(ctx, API, dc)?;
    let Some(spots) = read_points(ctx, API, &target, points, count)? else {
        return Ok(Reply::Return(FALSE));
    };
    draw_bezier(ctx, API, &target, &spots, false)?;
    Ok(Reply::Return(TRUE))
}

/// GDI の PolyBezierTo: 現在の位置から 3 次のベジェ曲線をペンで引き、位置は最後の点に移る。
///
/// # 契約
/// - 拒む: DC でない、`draw_bezier` の拒むものは `End`
/// - 後: 点の数が 3 の倍数でなければ FALSE。そうでなければ現在の位置から 3 点ごとの区間を曲線で結び、位置を最後に使った点 (論理の座標) にして TRUE
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 点の列を読むために借りる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdi>, (u32, u32, u32)) -> Result<Reply, End>)]
pub(in crate::win::gdi32) fn poly_bezier_to(ctx: &mut Ctx<'_, '_, Gdi>, (dc, points, count): (u32, u32, u32)) -> Result<Reply, End> {
    const API: &str = "PolyBezierTo";
    if dc == 0 {
        return Ok(Reply::Return(FALSE));
    }
    // 実機は点の数が 3 の倍数でなければ FALSE (gdipoly.golden の bezto.few)。
    if count < 3 || count % 3 != 0 {
        return Ok(Reply::Return(FALSE));
    }
    if crate::win::gdi32::path::is_recording(ctx, dc) {
        crate::win::gdi32::pathrec::record_polyto(ctx, dc, points, count, true);
        return Ok(Reply::Return(TRUE));
    }
    let target = draw_target(ctx, API, dc)?;
    let Some(spots) = read_points(ctx, API, &target, points, count)? else {
        return Ok(Reply::Return(FALSE));
    };
    draw_bezier(ctx, API, &target, &spots, true)?;
    // 位置は最後に使った点の論理の座標 (3 の倍数に満たない端数は使わない)。
    let used = count.checked_div(3).unwrap_or(0).saturating_mul(3);
    let last_index = used.checked_sub(1).ok_or(state("点の列"))?;
    set_position_to_point(ctx, API, dc, points, last_index)?;
    Ok(Reply::Return(TRUE))
}

/// 点の列の `index` 番目を読んで現在の位置にする (論理の座標)。
///
/// # 契約
/// - 前: `points` に `index` 番目の点がある
/// - 拒む: 読めない点なら `End`
/// - 後: 位置はその点の論理の座標 @test(sake::guests gditext::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 点を読むために借りる
///
/// 篩型で絞らない: 番地や語はどの値でも (ゲストのメモリを読み書きするだけ)
#[flux_rs::spec(fn(&mut Ctx<Gdi>, &str, u32, u32, u32) -> Result<(), End>)]
pub(super) fn set_position_to_point(ctx: &mut Ctx<'_, '_, Gdi>, api: &'static str, dc: u32, points: u32, index: u32) -> Result<(), End> {
    let logical = read_logical_point(ctx, api, points, index)?;
    let current = ctx.dll_mut().dc_state_mut(Hgdi(dc)).ok_or(state("DC が無い"))?;
    current.attributes.position = logical;
    Ok(())
}

/// 実数の再帰によるベジェの平坦化 — 32 ビットの平坦化器を越える大きい曲線の退避。
/// 二次差分の大きさが 2/3 画素を下回るまで半分に割る (kikizake path arcflat で fitting した規則)。
///
/// # 契約
/// - 前: 制御点は 28.4 固定小数点の 4 つ
/// - 拒む: 失敗しない
/// - 後: 最初の点の次から終点までの 28.4 の点の列
/// - 変える: なし
/// - 失敗: 何も変えない
#[flux_rs::spec(fn([(i64, i64); 4]) -> Vec<(i64, i64)>)]
fn bezier_flatten_fallback(p: [(i64, i64); 4]) -> Vec<(i64, i64)> {
    let f = p.map(|q| (sake_cpu::integer::f64_from_i64(q.0) / 16.0, sake_cpu::integer::f64_from_i64(q.1) / 16.0));
    let mut out = Vec::new();
    flatten_fallback_rec(f[0], f[1], f[2], f[3], &mut out, 0);
    out
}

/// 再帰の本体 — 端点を 28.4 に丸めて足す。
///
/// # 契約
/// - 前: 制御点は実数の 4 つ
/// - 拒む: 失敗しない
/// - 後: 分割の葉の点を丸めて out に足す
/// - 変える: out
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: 切れ端はどの長さでも、座標はどの値でも (算術するだけ)
#[flux_rs::spec(fn((f64, f64), (f64, f64), (f64, f64), (f64, f64), &mut Vec<(i64, i64)>, u32))]
fn flatten_fallback_rec(p0: (f64, f64), p1: (f64, f64), p2: (f64, f64), p3: (f64, f64), out: &mut Vec<(i64, i64)>, depth: u32) {
    subdivide_bezier_f64(p0, p1, p2, p3, depth, &mut |q| {
        out.push((crate::win::gdi32::xform::round_half_up(q.0 * 16.0), crate::win::gdi32::xform::round_half_up(q.1 * 16.0)));
    });
}

/// 実数の再帰でベジェを半分に分け、平らになった葉の終点を順に `emit` へ渡す。
/// 二次差分の大きさが 2/3 画素を下回るまで割る (kikizake path arcflat で fitting した規則)。
///
/// # 契約
/// - 前: 制御点は実数の 4 つ
/// - 拒む: 失敗しない
/// - 後: 最初の点の次から終点まで、分割の葉の点を順に emit へ渡す
/// - 変える: emit
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: 座標はどの値でも (算術するだけ)
#[flux_rs::spec(fn((f64, f64), (f64, f64), (f64, f64), (f64, f64), u32, &mut F))]
pub(in crate::win::gdi32) fn subdivide_bezier_f64<F: FnMut((f64, f64))>(p0: (f64, f64), p1: (f64, f64), p2: (f64, f64), p3: (f64, f64), depth: u32, emit: &mut F) {
    if bezier_flat_f64(p0, p1, p2, p3) || depth >= 20 {
        emit(p3);
        return;
    }
    let mid = |a: (f64, f64), b: (f64, f64)| -> (f64, f64) { (f64::midpoint(a.0, b.0), f64::midpoint(a.1, b.1)) };
    let m01 = mid(p0, p1);
    let m12 = mid(p1, p2);
    let m23 = mid(p2, p3);
    let m012 = mid(m01, m12);
    let m123 = mid(m12, m23);
    let m0123 = mid(m012, m123);
    subdivide_bezier_f64(p0, m01, m012, m0123, depth.wrapping_add(1), emit);
    subdivide_bezier_f64(m0123, m123, m23, p3, depth.wrapping_add(1), emit);
}

/// 制御点の列の二次差分 — 曲率の代理。
///
/// # 契約
/// - 拒む: 失敗しない
/// - 後: 二次差分の大きさの大きい方が 2/3 画素より小さければ true (kikizake path arcflat で fitting)
///
/// 篩型で絞らない: 座標はどの値でも (算術するだけ)
#[flux_rs::spec(fn((f64, f64), (f64, f64), (f64, f64), (f64, f64)) -> bool)]
pub(in crate::win::gdi32) fn bezier_flat_f64(p0: (f64, f64), p1: (f64, f64), p2: (f64, f64), p3: (f64, f64)) -> bool {
    let d1x = p0.0 - 2.0 * p1.0 + p2.0;
    let d1y = p0.1 - 2.0 * p1.1 + p2.1;
    let d2x = p1.0 - 2.0 * p2.0 + p3.0;
    let d2y = p1.1 - 2.0 * p2.1 + p3.1;
    let n1 = d1x * d1x + d1y * d1y;
    let n2 = d2x * d2x + d2y * d2y;
    // 2/3 の二乗と比べる (sqrt を避ける)
    n1.max(n2) < (2.0 / 3.0) * (2.0 / 3.0)
}
