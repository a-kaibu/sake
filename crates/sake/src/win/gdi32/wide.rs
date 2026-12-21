//! 太いペンの幾何。win32k の Hobby pen・キャップ・ジョインを 28.4 固定小数点で組み立てる。
//!
//! ここでは画素を書かず、開いた折れ線を塗るべき閉じた輪郭へ変える。走査と ROP2 の適用は
//! `draw` が行う。幾何は WidenPath/GetPath の実機測定と、直接描いた画素への照合で決めた。
//! 零長さの線では、整数画素の中心に置くペン頂点を 1/16 画素だけ中心へ寄せる。
use crate::win::division::floor_div;

use core::cmp::Ordering;

/// 28.4 固定小数点の点。
type Pt = (i128, i128);

/// ペンの先の形。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Cap {
    /// 丸い先。
    Round,
    /// 四角く突き出た先。
    Square,
    /// 端で切りそろえた先。
    Flat,
}

/// 折れ目の形。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Join {
    /// 丸い折れ目。
    Round,
    /// 斜めに切った折れ目。
    Bevel,
    /// 側線を延ばして交わらせる折れ目。
    Miter,
}

/// Hobby pen 1 画素。
const HOBBY1: &[(i32, i32)] = &[(0, -8), (-8, 0), (0, 8), (8, 0)];
/// Hobby pen 2 画素。
const HOBBY2: &[(i32, i32)] = &[(8, -16), (-8, -16), (-16, 0), (-8, 16), (8, 16), (16, 0)];
/// Hobby pen 3 画素。
const HOBBY3: &[(i32, i32)] = &[(8, -24), (-8, -24), (-24, -8), (-24, 8), (-8, 24), (8, 24), (24, 8), (24, -8)];
/// Hobby pen 4 画素。
const HOBBY4: &[(i32, i32)] = &[(8, -32), (-8, -32), (-24, -24), (-32, -8), (-32, 8), (-24, 24), (-8, 32), (8, 32), (24, 24), (32, 8), (32, -8), (24, -24)];
/// Hobby pen 5 画素。
const HOBBY5: &[(i32, i32)] = &[(8, -40), (-8, -40), (-24, -32), (-32, -24), (-40, -8), (-40, 8), (-32, 24), (-24, 32), (-8, 40), (8, 40), (24, 32), (32, 24), (40, 8), (40, -8), (32, -24), (24, -32)];
/// Hobby pen 6 画素。
const HOBBY6: &[(i32, i32)] = &[(8, -48), (-8, -48), (-24, -40), (-40, -24), (-48, -8), (-48, 8), (-40, 24), (-24, 40), (-8, 48), (8, 48), (24, 40), (40, 24), (48, 8), (48, -8), (40, -24), (24, -40)];
/// Hobby pen の表。
const HOBBY: [&[(i32, i32)]; 6] = [HOBBY1, HOBBY2, HOBBY3, HOBBY4, HOBBY5, HOBBY6];
/// この幅 (28.4) 未満は Hobby pen。6.5 画素。
const HOBBY_LIMIT: i128 = 104;

/// 飽和の加算。座標は通常の面では桁に余裕があるが、API 境界の整数でも安全性を崩さないため。
///
/// # 契約
/// - 後: `a + b` の飽和値
///
/// 篩型で絞らない: 整数を受け取らず返さない
#[flux_rs::spec(fn(i128, i128) -> i128)]
const fn add(a: i128, b: i128) -> i128 {
    a.saturating_add(b)
}

/// 飽和の減算。
///
/// # 契約
/// - 後: `a - b` の飽和値
///
/// 篩型で絞らない: 整数を受け取らず返さない
#[flux_rs::spec(fn(i128, i128) -> i128)]
const fn sub(a: i128, b: i128) -> i128 {
    a.saturating_sub(b)
}

/// 飽和の乗算。
///
/// # 契約
/// - 後: `a × b` の飽和値
///
/// 篩型で絞らない: 整数を受け取らず返さない
#[flux_rs::spec(fn(i128, i128) -> i128)]
const fn mul(a: i128, b: i128) -> i128 {
    a.saturating_mul(b)
}

/// 飽和の符号反転。
///
/// # 契約
/// - 後: `-a` の飽和値
///
/// 篩型で絞らない: 整数を受け取らず返さない
#[flux_rs::spec(fn(i128) -> i128)]
const fn neg(a: i128) -> i128 {
    a.saturating_neg()
}


/// 幅に対応する Hobby pen。6.5 画素以上の扁平な楕円ペンはまだ測っていない。
///
/// # 契約
/// - 前: `width` は 28.4 の幅
/// - 拒む: なし
/// - 後: 6.5 画素未満なら Hobby pen。他は `None`
///
/// 篩型で絞らない: 番号や語はどの値でも (表を引くか写すだけ)
#[flux_rs::spec(fn(i128) -> Option<&[(i32, i32)]>)]
fn hobby_pen(width: i128) -> Option<&'static [(i32, i32)]> {
    if width >= HOBBY_LIMIT {
        return None;
    }
    let n = floor_div(add(width, 8), 16).clamp(1, 6);
    let index = usize::try_from(n.saturating_sub(1)).unwrap_or(0);
    HOBBY.get(index).copied()
}

/// ペンの頂点を固定小数点で読む。
///
/// # 契約
/// - 前: `index < pen.len()`
/// - 後: ペンの中心を原点とする 28.4 の頂点
///
/// 篩型で絞らない: 番号や語はどの値でも (表を引くか写すだけ)
#[flux_rs::spec(fn(&[(i32, i32)], usize) -> Pt)]
fn vertex(pen: &[(i32, i32)], index: usize) -> Pt {
    let (x, y) = pen.get(index).copied().unwrap_or((0, 0));
    (i128::from(x), i128::from(y))
}

/// 半画素 (8/16) の格子へ、0 から遠い側へ丸める。
///
/// # 契約
/// - 後: 最も近い 8 の倍数。ちょうど半分なら 0 から遠い側
///
/// 篩型で絞らない: 整数を受け取らず返さない
#[flux_rs::spec(fn(i128) -> i128)]
fn half_pixel(value: i128) -> i128 {
    let magnitude = floor_div(add(value.saturating_abs(), 4), 8);
    mul(value.signum(), mul(8, magnitude))
}

/// 線分に対するペンの左右の draw vertex。
///
/// ペンの辺と平行なときは、線分の向きを右向き (急な線では下向き) に正規化したときに
/// より先へ進む頂点を取る。実機の WidenPath で測った規則。
///
/// # 契約
/// - 前: `pen` は偶数個の頂点を持ち、中心で点対称。`(dx, dy)` は 0 でない方向
/// - 後: 左と右の頂点の番号
///
/// 篩型で絞らない: 番号や語はどの値でも (表を引くか写すだけ)
#[flux_rs::spec(fn(&[(i32, i32)], i128, i128) -> (usize, usize))]
fn draw_vertices(pen: &[(i32, i32)], dx: i128, dy: i128) -> (usize, usize) {
    let n = pen.len();
    let axis_vertex = pen.iter().any(|&(_, y)| y == 0);
    let adx = dx.saturating_abs();
    let ady = dy.saturating_abs();
    let steep = ady > mul(2, adx) || (ady == mul(2, adx) && axis_vertex);
    let negative = if steep { dy < 0 } else { dx < 0 || (dx == 0 && dy < 0) };
    let sign = if negative { -1 } else { 1 };
    let mut best = 0usize;
    let mut best_h = i128::MIN;
    let mut best_along = i128::MIN;
    for (index, &(x32, y32)) in pen.iter().enumerate() {
        let (x, y) = (i128::from(x32), i128::from(y32));
        let h = sub(mul(dy, x), mul(dx, y));
        let along = mul(sign, add(mul(dx, x), mul(dy, y)));
        if h > best_h || (h == best_h && along > best_along) {
            best_h = h;
            best_along = along;
            best = index;
        }
    }
    let half = n.checked_div(2).unwrap_or(0);
    (best, add_usize(best, half).checked_rem(n).unwrap_or(0))
}

/// usize の飽和加算。
///
/// # 契約
/// - 後: `a + b` の飽和値
///
/// 篩型で絞らない: 番号や語はどの値でも (表を引くか写すだけ)
#[flux_rs::spec(fn(usize, usize) -> usize)]
const fn add_usize(a: usize, b: usize) -> usize {
    a.saturating_add(b)
}

/// 有理数 `num / den` を半画素の格子へ丸める。win32k の式は `8 floor((v + 4) / 8)`。
///
/// # 契約
/// - 前: `den > 0`
/// - 後: 最も近い 8 の倍数。ちょうど半分なら正の無限大側
///
/// 篩型で絞らない: 整数を受け取らず返さない
#[flux_rs::spec(fn(i128, i128) -> i128)]
fn round_half_grid(num: i128, den: i128) -> i128 {
    mul(8, floor_div(add(num, mul(4, den)), mul(8, den)))
}

/// 平らな側線のペン中心からの垂直ベクトル。
///
/// ペン境界で接線が線分と平行になる点を、draw vertex と隣の頂点の間で放物線補間し、
/// 線分の向きに応じた半単位の偏りを足して半画素の格子へ丸める。放物線補間は有理数なので
/// 浮動小数点を通さない。
///
/// # 契約
/// - 前: `pen` は `width` の Hobby pen。`(dx, dy)` は 0 でない方向
/// - 後: 右側線のずれ (左側線はその逆)
///
/// 篩型で絞らない: 番号や語はどの値でも (表を引くか写すだけ)
#[flux_rs::spec(fn(&[(i32, i32)], i128, i128, i128) -> Pt)]
fn flat_vector(pen: &[(i32, i32)], width: i128, dx0: i128, dy0: i128) -> Pt {
    let _ = width;
    let flip = dx0 < 0 || (dx0 == 0 && dy0 < 0);
    let dx = if flip { neg(dx0) } else { dx0 };
    let dy = if flip { neg(dy0) } else { dy0 };
    let nx = neg(dy);
    let ny = dx;
    let n = pen.len();
    let mut best = 0usize;
    let mut best_h = i128::MIN;
    for (index, &(x32, y32)) in pen.iter().enumerate() {
        let h = add(mul(nx, i128::from(x32)), mul(ny, i128::from(y32)));
        if h > best_h {
            best_h = h;
            best = index;
        }
    }
    let previous = vertex(pen, add_usize(best, n.saturating_sub(1)).checked_rem(n).unwrap_or(0));
    let next = vertex(pen, add_usize(best, 1).checked_rem(n).unwrap_or(0));
    let draw = vertex(pen, best);
    let hp = add(mul(nx, previous.0), mul(ny, previous.1));
    let hn = add(mul(nx, next.0), mul(ny, next.1));
    let (near, high_near, high_other) = if hp >= hn { (previous, hp, hn) } else { (next, hn, hp) };
    let den = mul(2, add(sub(best_h, high_near), sub(best_h, high_other)));
    if den <= 0 {
        return if flip { (neg(draw.0), neg(draw.1)) } else { draw };
    }
    let wnum = sub(high_near, high_other);
    let coordinate = |d: i128, b: i128, bias_sign: i128| {
        let mut num = mul(d, den);
        num = add(num, mul(sub(b, d), wnum));
        num = add(num, mul(bias_sign, den.checked_div(2).unwrap_or(1)));
        round_half_grid(num, den)
    };
    let vx = coordinate(draw.0, near.0, dy.signum());
    let vy = coordinate(draw.1, near.1, dx.signum());
    if flip { (neg(vx), neg(vy)) } else { (vx, vy) }
}

/// `2a / sqrt(len2)` と整数 `b` の大小。平方は符号ごとに比べる。
///
/// # 契約
/// - 前: `len2 > 0`
/// - 後: 左辺と右辺の大小
///
/// 篩型で絞らない: 整数を受け取らず返さない
#[flux_rs::spec(fn(i128, i128, i128) -> Ordering)]
fn cmp_scaled_sqrt(a: i128, len2: i128, b: i128) -> Ordering {
    if a == 0 {
        return 0i128.cmp(&b);
    }
    if b == 0 {
        return a.cmp(&0);
    }
    let a_negative = a < 0;
    let b_negative = b < 0;
    if a_negative != b_negative {
        return if a_negative { Ordering::Less } else { Ordering::Greater };
    }
    let am = mul(2, a.saturating_abs());
    let bm = b.saturating_abs();
    let left = mul(am, am);
    let right = mul(mul(bm, bm), len2);
    let magnitude_order = left.cmp(&right);
    if a_negative { magnitude_order.reverse() } else { magnitude_order }
}

/// `a / sqrt(len2) + 1/2` と整数 `q` の大小。
///
/// # 契約
/// - 前: `len2 > 0`
/// - 後: 左辺と右辺の大小
///
/// 篩型で絞らない: 整数を受け取らず返さない
#[flux_rs::spec(fn(i128, i128, i128) -> Ordering)]
fn cmp_halfsqrt_to_int(a: i128, len2: i128, q: i128) -> Ordering {
    let b = sub(mul(2, q), 1);
    cmp_scaled_sqrt(a, len2, b)
}

/// `a / sqrt(len2) + 1/2` の床。値の範囲はペンの半径に限られるので整数で走査する。
///
/// # 契約
/// - 前: `len2 > 0`。`limit` は `abs(a / sqrt(len2)) + 1` 以上
/// - 後: 式の床
///
/// 篩型で絞らない: 整数を受け取らず返さない
#[flux_rs::spec(fn(i128, i128, i128) -> i128)]
fn floor_halfsqrt(a: i128, len2: i128, limit: i128) -> i128 {
    let lo = neg(add(limit, 1));
    let hi = add(limit, 1);
    let mut answer = lo;
    let mut q = lo;
    while q <= hi {
        if cmp_halfsqrt_to_int(a, len2, q) == Ordering::Less {
            break;
        }
        answer = q;
        q = add(q, 1);
    }
    answer
}

/// 四角いキャップの線分方向への延長。幅の半分を線分へ射影し、最も近い整数へ丸める。
///
/// # 契約
/// - 前: `(dx, dy)` は 0 でない方向。`width` は 28.4 の幅
/// - 後: キャップの延長 (28.4)
///
/// 篩型で絞らない: 整数を受け取らず返さない
#[flux_rs::spec(fn(i128, i128, i128) -> Pt)]
fn square_extension(width: i128, dx: i128, dy: i128) -> Pt {
    let len2 = add(mul(dx, dx), mul(dy, dy));
    if len2 == 0 {
        return (0, 0);
    }
    let radius = width.checked_div(2).unwrap_or(0);
    let limit = add(radius, 1);
    (
        floor_halfsqrt(mul(dx, radius), len2, limit),
        floor_halfsqrt(mul(dy, radius), len2, limit),
    )
}

/// 線分ひとつの幾何。
#[derive(Clone, Copy)]
struct Seg {
    dx: i128,
    dy: i128,
    left: usize,
    right: usize,
    perpendicular: Pt,
    extension: Pt,
}

/// 折れ目の向き。0 はまっすぐ、符号は外側を決める。
///
/// # 契約
/// - 前: 2 つの方向は 0 でない
/// - 後: 外積の符号。逆転では win32k の外側の規則
///
/// 篩型で絞らない: 整数を受け取らず返さない
#[flux_rs::spec(fn(i128, i128, i128, i128) -> i128)]
const fn turn_sign(ax: i128, ay: i128, bx: i128, by: i128) -> i128 {
    let cross = sub(mul(ax, by), mul(ay, bx));
    if cross != 0 {
        return cross.signum();
    }
    if add(mul(ax, bx), mul(ay, by)) >= 0 {
        return 0;
    }
    let sx = if ax >= 0 { 1 } else { -1 };
    let sy = if ay >= 0 { 1 } else { -1 };
    let swap = ay.saturating_abs() > ax.saturating_abs() || (ay.saturating_abs() == ax.saturating_abs() && ay > 0);
    if (mul(sx, sy) < 0) == swap { 1 } else { -1 }
}

/// 有理数 `num / den` を最も近い整数へ丸める。半分は正の無限大側。
///
/// # 契約
/// - 前: `den > 0`
/// - 後: `num / den + 1/2` の床
///
/// 篩型で絞らない: 整数を受け取らず返さない
#[flux_rs::spec(fn(i128, i128) -> i128)]
fn round_ratio(num: i128, den: i128) -> i128 {
    floor_div(add(mul(2, num), den), mul(2, den))
}

/// マイターの交点。長さが限度を越えるときは `None` (win32k はベベルに落とす)。
///
/// # 契約
/// - 前: `width > 0`。`limit` は半幅に対する倍率
/// - 拒む: なし
/// - 後: 折れ目の中心からのずれ (28.4)。限度を越えるか平行なら `None`
///
/// 篩型で絞らない: 整数を受け取らず返さない
#[flux_rs::spec(fn(Pt, Pt, Pt, Pt, i128, i128) -> Option<Pt>)]
fn miter_point(sa: Pt, da: Pt, sb: Pt, db: Pt, width: i128, limit: i128) -> Option<Pt> {
    let mut den = sub(mul(da.0, db.1), mul(da.1, db.0));
    if den == 0 {
        return None;
    }
    let wx = sub(sb.0, sa.0);
    let wy = sub(sb.1, sa.1);
    let tnum = sub(mul(wx, db.1), mul(wy, db.0));
    let mut numx = add(mul(sa.0, den), mul(da.0, tnum));
    let mut numy = add(mul(sa.1, den), mul(da.1, tnum));
    if den < 0 {
        den = neg(den);
        numx = neg(numx);
        numy = neg(numy);
    }
    // 丸める前の交点で長さを検査する: sqrt((nx/den)^2 + (ny/den)^2) > limit * width / 2。
    let length2 = add(mul(numx, numx), mul(numy, numy));
    let maximum = mul(mul(limit, width), den);
    if mul(4, length2) > mul(maximum, maximum) {
        return None;
    }
    Some((round_ratio(numx, den), round_ratio(numy, den)))
}

/// 小さい固定小数点のベクトルを角度の順序付けのためだけに倍精度へ写す。
/// Hobby pen の範囲では値は小さく、倍精度では正確。
///
/// # 契約
/// - 前: `value` は Hobby pen のずれの範囲
/// - 後: 同じ値の倍精度
///
/// 篩型で絞らない: 整数を受け取らず返さない
#[flux_rs::spec(fn(i128) -> f64)]
fn small_float(value: i128) -> f64 {
    f64::from(i32::try_from(value).unwrap_or(0))
}

/// 開いた折れ線の輪郭を組み立てる器。
struct Outliner {
    width: i128,
    cap: Cap,
    join: Join,
    pen: &'static [(i32, i32)],
    round_round: bool,
    round_join_sides: bool,
    max_x: i128,
    points: Vec<Pt>,
    out: Vec<Vec<Pt>>,
}

impl Outliner {
    /// 器を作る。
    ///
    /// # 契約
    /// - 前: `pen` は偶数個の頂点を持ち中心で点対称
    /// - 後: 空の器
    ///
    /// 篩型で絞らない: 番号や語はどの値でも (表を引くか写すだけ)
    #[flux_rs::spec(fn(i128, Cap, Join, &[(i32, i32)]) -> Outliner)]
    fn new(width: i128, cap: Cap, join: Join, pen: &'static [(i32, i32)]) -> Outliner {
        let max_x = pen.iter().map(|&(x, _)| i128::from(x).saturating_abs()).max().unwrap_or(0);
        Outliner {
            width,
            cap,
            join,
            pen,
            round_round: cap == Cap::Round && join == Join::Round,
            round_join_sides: join == Join::Round && cap != Cap::Flat,
            max_x,
            points: Vec::new(),
            out: Vec::new(),
        }
    }

    /// 線分の幾何を作る。
    ///
    /// # 契約
    /// - 前: `a != b`
    /// - 後: 方向・draw vertex・垂直ベクトル・キャップの延長
    fn seg(&self, a: Pt, b: Pt) -> Seg {
        let dx = sub(b.0, a.0);
        let dy = sub(b.1, a.1);
        let (left, right) = draw_vertices(self.pen, dx, dy);
        Seg {
            dx,
            dy,
            left,
            right,
            perpendicular: flat_vector(self.pen, self.width, dx, dy),
            extension: square_extension(self.width, dx, dy),
        }
    }

    /// 点へずれを足した頂点を並べる。
    ///
    /// # 契約
    /// - 後: `points` に頂点を足す
    /// - 変える: self
    fn push(&mut self, p: Pt, v: Pt) {
        self.points.push((add(p.0, v.0), add(p.1, v.1)));
    }

    /// ペン頂点 `index` を点 `p` の周りに置く。`p` が整数画素なら 1/16 画素だけ内側へ寄せる。
    ///
    /// # 契約
    /// - 前: `index < pen.len()`
    /// - 後: `points` に頂点を足す
    /// - 変える: self
    ///
    /// 篩型で絞らない: 番号や語はどの値でも (表を引くか写すだけ)
    #[flux_rs::spec(fn(&mut Self, Pt, usize))]
    fn pen_at(&mut self, p: Pt, index: usize) {
        let q = vertex(self.pen, index);
        let on_pixel = p.0.checked_rem(16).unwrap_or(0) == 0 && p.1.checked_rem(16).unwrap_or(0) == 0;
        let pulled = if on_pixel { (sub(q.0, q.0.signum()), sub(q.1, q.1.signum())) } else { q };
        self.push(p, pulled);
    }

    /// ペン頂点を `a` から `b` までペンの順にたどる。
    ///
    /// # 契約
    /// - 前: `a` と `b` はペンの番号
    /// - 後: 指定した端を含む頂点を `points` へ足す
    /// - 変える: self
    ///
    /// 篩型で絞らない: 番号や語はどの値でも (表を引くか写すだけ)
    #[flux_rs::spec(fn(&mut Self, Pt, usize, usize, bool, bool))]
    fn walk(&mut self, p: Pt, a: usize, b: usize, include_a: bool, include_b: bool) {
        if include_a {
            self.pen_at(p, a);
        }
        if a == b {
            return;
        }
        let n = self.pen.len();
        let mut k = add_usize(a, 1).checked_rem(n).unwrap_or(0);
        while k != b {
            self.pen_at(p, k);
            k = add_usize(k, 1).checked_rem(n).unwrap_or(0);
        }
        if include_b {
            self.pen_at(p, b);
        }
    }

    /// 側線のずれ `a` から `b` までの楔形に入るペン頂点を並べる。
    ///
    /// 頂点が端の半直線に乗るときだけ、指定に従って端に含める。角度の順序は参照実装と同じく
    /// 倍精度の atan2 で決めるが、半直線への乗り方は整数の外積で決める。
    ///
    /// # 契約
    /// - 前: `a` と `b` は 0 でないずれ
    /// - 後: 楔形の頂点を `points` へ足す
    /// - 変える: self
    fn wedge(&mut self, p: Pt, a: Pt, b: Pt, start_include: bool, end_include: bool) {
        let tau = std::f64::consts::TAU;
        let start_angle = libm::atan2(small_float(a.1), small_float(a.0));
        let angle_of = |q: Pt| {
            let angle = libm::atan2(small_float(q.1), small_float(q.0));
            let mut value = (start_angle - angle) % tau;
            if value < 0.0 {
                value += tau;
            }
            value
        };
        let on_ray = |ray: Pt, q: Pt| {
            sub(mul(ray.0, q.1), mul(ray.1, q.0)) == 0 && add(mul(ray.0, q.0), mul(ray.1, q.1)) > 0
        };
        let width_angle = if on_ray(a, b) { tau } else { angle_of(b) };
        let mut list: Vec<(f64, usize)> = Vec::new();
        for index in 0..self.pen.len() {
            let q = vertex(self.pen, index);
            if on_ray(a, q) {
                if start_include {
                    list.push((0.0, index));
                }
            } else if on_ray(b, q) {
                if end_include {
                    list.push((width_angle, index));
                }
            } else {
                let angle = angle_of(q);
                if angle < width_angle {
                    list.push((angle, index));
                }
            }
        }
        list.sort_by(|left, right| left.0.total_cmp(&right.0));
        for (_, index) in list {
            self.pen_at(p, index);
        }
    }

    /// 折れ目での片側のずれ。
    ///
    /// # 契約
    /// - 前: `right` は右側なら真
    /// - 後: 線分の側線のずれ
    fn join_side(&self, seg: &Seg, right: bool) -> Pt {
        if self.round_join_sides {
            let q = vertex(self.pen, if right { seg.right } else { seg.left });
            (half_pixel(q.0), half_pixel(q.1))
        } else if right {
            seg.perpendicular
        } else {
            (neg(seg.perpendicular.0), neg(seg.perpendicular.1))
        }
    }

    /// キャップでの片側のずれ。
    ///
    /// # 契約
    /// - 前: `right` は右側なら真
    /// - 後: 線分の側線のずれ
    fn cap_side(&self, seg: &Seg, right: bool) -> Pt {
        if self.round_round {
            let q = vertex(self.pen, if right { seg.right } else { seg.left });
            (half_pixel(q.0), half_pixel(q.1))
        } else if right {
            seg.perpendicular
        } else {
            (neg(seg.perpendicular.0), neg(seg.perpendicular.1))
        }
    }

    /// キャップを置く。始点では線分の後ろへ回り、終点では前へ回る。
    ///
    /// # 契約
    /// - 前: `seg` は点 `p` から出るか `p` へ入る線分
    /// - 後: キャップの頂点を `points` へ足す
    /// - 変える: self
    fn cap_at(&mut self, p: Pt, seg: &Seg, start: bool) {
        if self.cap == Cap::Round {
            // 始点は左側から右側へ、終点は右側から左側へ回る。
            let first_right = !start;
            let first = self.cap_side(seg, first_right);
            let second = self.cap_side(seg, !first_right);
            self.push(p, first);
            if self.round_round {
                let from = if start { seg.left } else { seg.right };
                let to = if start { seg.right } else { seg.left };
                self.walk(p, from, to, false, false);
            } else {
                self.wedge(p, first, (neg(first.0), neg(first.1)), true, false);
            }
            self.push(p, second);
            return;
        }
        let first = self.cap_side(seg, !start);
        let second = self.cap_side(seg, start);
        if self.cap == Cap::Square {
            let extension = if start { (neg(seg.extension.0), neg(seg.extension.1)) } else { seg.extension };
            self.push(p, (add(first.0, extension.0), add(first.1, extension.1)));
            self.push(p, (add(second.0, extension.0), add(second.1, extension.1)));
        } else {
            self.push(p, first);
            self.push(p, second);
        }
    }

    /// 折れ目の片側を置く。
    ///
    /// # 契約
    /// - 前: 輪郭の順に `before` から `after` へ進む。`right` は右側なら真
    /// - 後: 折れ目の頂点を `points` へ足す
    /// - 変える: self
    fn join_at(&mut self, p: Pt, before: &Seg, after: &Seg, right: bool, outer: bool) {
        let sa = self.join_side(before, right);
        let sb = self.join_side(after, right);
        let da = if right { before.right } else { before.left };
        let db = if right { after.right } else { after.left };
        if self.round_join_sides && da == db {
            self.push(p, sa);
            return;
        }
        self.push(p, sa);
        if outer {
            match self.join {
                Join::Round => {
                    if self.round_join_sides {
                        let q = vertex(self.pen, db);
                        let steep = after.dy.saturating_abs() > after.dx.saturating_abs();
                        let include = !right && steep && q.0.saturating_abs() == self.max_x && mul(q.0, q.1) <= 0;
                        self.walk(p, da, db, false, include);
                    } else {
                        let anti = sa.0 == neg(sb.0) && sa.1 == neg(sb.1);
                        self.wedge(p, sa, sb, !anti, !anti);
                    }
                }
                Join::Bevel => {}
                Join::Miter => {
                    if let Some(miter) = miter_point(sa, (before.dx, before.dy), sb, (after.dx, after.dy), self.width, 10) {
                        self.push(p, miter);
                    }
                }
            }
        } else {
            self.points.push(p);
            if self.join == Join::Round && self.cap == Cap::Flat {
                self.push(p, sb);
                self.wedge(p, sb, sa, false, false);
                self.push(p, sa);
                self.points.push(p);
            }
        }
        self.push(p, sb);
    }

    /// たまった頂点をひとつの閉じた輪郭として出す。
    ///
    /// # 契約
    /// - 後: 連続した重複と末尾の始点の繰り返しを除き、3 頂点以上なら `out` へ足す
    /// - 変える: self
    fn flush(&mut self) {
        let mut figure: Vec<Pt> = Vec::new();
        let mut last: Option<Pt> = None;
        for point in self.points.iter().copied() {
            if last != Some(point) {
                figure.push(point);
                last = Some(point);
            }
        }
        while figure.len() >= 2 && figure.first() == figure.last() {
            figure.pop();
        }
        if figure.len() >= 3 {
            self.out.push(figure);
        }
        self.points.clear();
    }

    /// 零長さの図形。丸いキャップではペン全体、他では何も描かない。
    ///
    /// 実機の直接描画では、整数画素の点に置く頂点を `pen_at` と同じく内側へ寄せる。
    ///
    /// # 契約
    /// - 前: `p` は 28.4 の点
    /// - 後: 丸いキャップならペンの輪郭を出す
    /// - 変える: self
    fn dot(&mut self, p: Pt) {
        if self.cap != Cap::Round {
            return;
        }
        for index in 0..self.pen.len() {
            self.pen_at(p, index);
        }
        self.flush();
    }

    /// 開いた折れ線の輪郭を組み立てる。
    ///
    /// # 契約
    /// - 前: `path` の連続する点は重ならない。頂点は 28.4
    /// - 後: 始点キャップ・右側・終点キャップ・左側の順で輪郭を出す
    /// - 変える: self
    ///
    /// 篩型で絞らない: 整数を受け取らず返さない
    #[flux_rs::spec(fn(&mut Self, &[Pt]))]
    fn open(&mut self, path: &[Pt]) {
        if path.len() < 2 {
            if let Some(&point) = path.first() {
                self.dot(point);
            }
            return;
        }
        let mut segs = Vec::new();
        for pair in path.windows(2) {
            let (Some(&a), Some(&b)) = (pair.first(), pair.get(1)) else { continue };
            segs.push(self.seg(a, b));
        }
        let (Some(&first_point), Some(&last_point), Some(first_seg), Some(last_seg)) = (path.first(), path.last(), segs.first(), segs.last()) else { return };
        self.cap_at(first_point, first_seg, true);
        for index in 0..segs.len().saturating_sub(1) {
            let (Some(s), Some(t), Some(&p)) = (segs.get(index), segs.get(add_usize(index, 1)), path.get(add_usize(index, 1))) else { continue };
            let turn = turn_sign(s.dx, s.dy, t.dx, t.dy);
            if turn == 0 {
                let side = self.join_side(s, true);
                self.push(p, side);
            } else {
                self.join_at(p, s, t, true, turn < 0);
            }
        }
        self.cap_at(last_point, last_seg, false);
        for index in (1..segs.len()).rev() {
            let (Some(s), Some(t), Some(&p)) = (segs.get(index), segs.get(index.saturating_sub(1)), path.get(index)) else { continue };
            let turn = turn_sign(t.dx, t.dy, s.dx, s.dy);
            if turn == 0 {
                let side = self.join_side(s, false);
                self.push(p, side);
            } else {
                self.join_at(p, s, t, false, turn > 0);
            }
        }
        self.flush();
    }
}

/// 連続して重なる点を除く。
///
/// # 契約
/// - 前: `points` は 28.4 の点
/// - 後: 連続する重複のない点の列
///
/// 篩型で絞らない: 切れ端はどの長さでも (読み書きするだけ)
#[flux_rs::spec(fn(&[(i64, i64)]) -> Vec<Pt>)]
fn distinct(points: &[(i64, i64)]) -> Vec<Pt> {
    let mut out: Vec<Pt> = Vec::new();
    for &(x, y) in points {
        let point = (i128::from(x), i128::from(y));
        if out.last().copied() != Some(point) {
            out.push(point);
        }
    }
    out
}

/// 開いた折れ線を太いペンの閉じた輪郭へ変える。
///
/// 戻り値の頂点は 28.4 固定小数点。輪郭は閉じ方を示す終点を繰り返さない。塗りは
/// WINDING の走査で行う必要がある。6.5 画素以上の扁平な楕円ペンでは `None`。
///
/// # 契約
/// - 前: `points` は装置の画素座標を 16 倍した 28.4 固定小数点
/// - 拒む: なし
/// - 後: Hobby pen の幅なら塗るべき輪郭。太すぎる幅なら `None`
/// - 変える: なし
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: 切れ端はどの長さでも (読み書きするだけ)
#[flux_rs::spec(fn(&[(i64, i64)], i64, Cap, Join) -> Option<Vec<Vec<(i64, i64)>>>)]
pub(crate) fn widen_open_fixed(points: &[(i64, i64)], width: i64, cap: Cap, join: Join) -> Option<Vec<Vec<(i64, i64)>>> {
    let width = i128::from(width);
    let pen = hobby_pen(width)?;
    let path = distinct(points);
    if path.is_empty() {
        return Some(Vec::new());
    }
    let mut outliner = Outliner::new(width, cap, join, pen);
    outliner.open(&path);
    let mut figures = Vec::new();
    for figure in outliner.out {
        let mut converted = Vec::new();
        for (x, y) in figure {
            converted.push((i64::try_from(x).unwrap_or(i64::MAX), i64::try_from(y).unwrap_or(i64::MAX)));
        }
        figures.push(converted);
    }
    Some(figures)
}

#[cfg(test)]
mod tests {
    use super::{Cap, Join, widen_open_fixed};

    /// 実機の lines ベンチマークの折れ線。
    fn bench() -> Vec<(i64, i64)> {
        [3, 3, 18, 4, 5, 19, 20, 20].as_chunks::<2>().0.iter().map(|&[x, y]| (i64::from(x).saturating_mul(16), i64::from(y).saturating_mul(16))).collect()
    }

    #[test]
    fn width5_square_miter_has_the_measured_outer_points() {
        let figures = widen_open_fixed(&bench(), 5 * 16, Cap::Square, Join::Miter).unwrap_or_default();
        let first = figures.first().map_or(&[][..], Vec::as_slice);
        assert!(first.contains(&(371, 30)));
        assert!(first.contains(&(-3, 338)));
    }

    #[test]
    fn zero_length_round_pen_is_pulled_in_on_a_pixel() {
        let figure = widen_open_fixed(&[(32, 192)], 2 * 16, Cap::Round, Join::Round).unwrap_or_default();
        let rows = figure.first().map_or(0, Vec::len);
        assert_eq!(rows, 6);
        assert!(figure.first().is_some_and(|f| f.contains(&(39, 177))));
    }

    #[test]
    fn whole_pixel_translations_preserve_wide_outlines() {
        let shift = |&(x, y): &(i64, i64)| (x.wrapping_sub(480), y.wrapping_add(80));
        let path = bench();
        let moved = path.iter().map(shift).collect::<Vec<_>>();
        // Hobby pen の上限 6.5 画素は含まない (幅は 28.4)。
        assert!(widen_open_fixed(&path, 104, Cap::Round, Join::Round).is_none());
        for width in [16, 32, 48, 64, 80, 96, 103] {
            for cap in [Cap::Round, Cap::Square, Cap::Flat] {
                for join in [Join::Round, Join::Miter, Join::Bevel] {
                    let original = widen_open_fixed(&path, width, cap, join).expect("輪郭");
                    let expected: Vec<Vec<_>> = original.iter().map(|f| f.iter().map(shift).collect()).collect();
                    assert_eq!(widen_open_fixed(&moved, width, cap, join), Some(expected));
                }
            }
        }
    }
}
