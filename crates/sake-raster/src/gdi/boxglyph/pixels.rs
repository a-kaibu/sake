//! 四角の集まりの字を画素にする。

use super::*;

/// グリフの矩形が k 倍細かい升目で灯す画素の集合: アウトラインを丸めた ppem の 1/64 ピクセルに置いて
/// k 倍し、画素の真ん中が辺を含めて入れば灯す。走査線が画素の真ん中の間で矩形を横切るときは
/// ドロップアウトの画素を灯す (ただし横切りのもう片方が灯っていれば灯さない)。
///
/// # 契約
/// - 前: k は正
/// - 後: 升目の画素の集合 (両方向で画素の真ん中の間の矩形があれば `None`) @test(sake::guests gdidraw::the_default_host_matches_windows)
pub(super) fn samples(z: &Scale, rs: &[(i64, i64, i64, i64)], k: i64) -> Option<sake_ordered::BTreeSet<(i64, i64)>> {
    if z.asked.italic {
        return slanted(z, rs, k);
    }
    let q = |v: i64| z.q(v).wrapping_mul(k);
    let rs: Vec<(i64, i64, i64, i64)> = rs.iter().map(|&(a, b, c, d)| (q(a), q(b), q(c), q(d))).collect();
    let mut lit = sake_ordered::BTreeSet::new();
    let (Some(mx), Some(my)) = (rs.iter().map(|x| x.0).min(), rs.iter().map(|x| x.1).min()) else {
        return Some(lit);
    };
    let (bx, by) = (ceil_div(mx.wrapping_sub(32), 64), ceil_div(my.wrapping_sub(32), 64));
    // 横切りのドロップアウトの画素ともう片方: 矩形の辺のある画素の真ん中より左なら右の画素がドロップアウト、
    // 黒い箱 (左辺を半分下に丸めた) より前なら左右が入れ替わる。
    let drop = |lo: i64, b: i64| {
        let p = floor_div(lo.wrapping_sub(32), 64);
        if p < b { (p.wrapping_add(1), p) } else { (p, p.wrapping_add(1)) }
    };
    let mut across = Vec::new();
    let mut down = Vec::new();
    for &(x0, y0, x1, y1) in &rs {
        let cols: Vec<i64> = (ceil_div(x0.wrapping_sub(32), 64)..=floor_div(x1.wrapping_sub(32), 64)).collect();
        let rows: Vec<i64> = (ceil_div(y0.wrapping_sub(32), 64)..=floor_div(y1.wrapping_sub(32), 64)).collect();
        for &i in &cols {
            for &j in &rows {
                lit.insert((i, j));
            }
        }
        match (cols.is_empty(), rows.is_empty()) {
            (false, false) => {}
            (true, false) => across.extend(rows.iter().map(|&j| (drop(x0, bx), j))),
            (false, true) => down.extend(cols.iter().map(|&i| (i, drop(y0, by)))),
            // 両方向で画素の真ん中の間の矩形: 測っていない
            (true, true) => return None,
        }
    }
    // ドロップアウトはもう片方が灯っていれば灯さない: 行の横切りは走査線の画素だけを見て、
    // 列の横切りはそれと行のドロップアウトを見る。
    let spans = lit.clone();
    for ((p, o), j) in across {
        if !spans.contains(&(o, j)) {
            lit.insert((p, j));
        }
    }
    let rows = lit.clone();
    for (i, (p, o)) in down {
        if !rows.contains(&(i, o)) {
            lit.insert((i, p));
        }
    }
    Some(lit)
}

/// 斜体の合成の平行四辺形が灯す画素: 矩形の角を丸めた ppem の 1/64 ピクセルでずらして k 倍し、
/// 画素の真ん中が辺を含めて入れば灯す。ドロップアウトは TrueType の simple dropout control の規則 3 に
/// 従う: 走査線が画素の真ん中を外す行では両方の交差が同じ中心間の線分に入れば左の画素を、
/// 列の中心を結ぶ垂直線分に両方の交点が入れば下の画素を灯す (どちらも両端が灯っていないとき)。
///
/// # 契約
/// - 前: k は正
/// - 後: 升目の画素の集合 (高さの無い線は `None`) @test(sake::guests gdidraw::the_default_host_matches_windows)
pub(super) fn slanted(z: &Scale, rs: &[(i64, i64, i64, i64)], k: i64) -> Option<sake_ordered::BTreeSet<(i64, i64)>> {
    let mut lit = sake_ordered::BTreeSet::new();
    let mut paras = Vec::new();
    for &(x0, y0, x1, y1) in rs {
        let ((a0, b0), (a1, b1)) = (z.point(x0, y0), z.point(x0, y1));
        let (c0, c1) = (z.point(x1, y0).0, z.point(x1, y1).0);
        let (a0, a1, c0, c1, b0, b1) = (a0.wrapping_mul(k), a1.wrapping_mul(k), c0.wrapping_mul(k), c1.wrapping_mul(k), b0.wrapping_mul(k), b1.wrapping_mul(k));
        let (dx, dy) = (a1.wrapping_sub(a0), b1.wrapping_sub(b0));
        if dy == 0 {
            // この升目で高さの無い線: ドロップアウトは測っていない
            return None;
        }
        paras.push((a0, b0, a1, b1, c0, c1));
        // 横の辺の y における x: x0 + dx (y - y0) / dy (dy を分母とする分数のまま)
        for j in ceil_div(b0.wrapping_sub(32), 64)..=floor_div(b1.wrapping_sub(32), 64) {
            let y = 64i64.wrapping_mul(j).wrapping_add(32);
            let (ln, rn) = (
                a0.wrapping_mul(dy).wrapping_add(dx.wrapping_mul(y.wrapping_sub(b0))),
                c0.wrapping_mul(dy).wrapping_add(dx.wrapping_mul(y.wrapping_sub(b0))),
            );
            // 画素 i の真ん中 64 i + 32 が [ln / dy, rn / dy] に入るもの
            let (i0, i1) = (ceil_div(ln.wrapping_sub(32i64.wrapping_mul(dy)), 64i64.wrapping_mul(dy)), floor_div(rn.wrapping_sub(32i64.wrapping_mul(dy)), 64i64.wrapping_mul(dy)));
            if i0 > i1 {
                // 走査線が画素の真ん中を外す行のドロップアウト: 両方の交差が同じ中心間の線分に入るなら、
                // その左の画素を灯す (simple dropout control の規則 3)。
                let il = floor_div(ln.wrapping_sub(32i64.wrapping_mul(dy)), 64i64.wrapping_mul(dy));
                if rn <= 64i64.wrapping_mul(il).wrapping_add(96).wrapping_mul(dy) {
                    lit.insert((il, j));
                }
                continue;
            }
            for i in i0..=i1 {
                lit.insert((i, j));
            }
        }
    }
    // 垂直のドロップアウト: 列の中心 x = 64 i + 32 を結ぶ中心間の垂直線分が両方の遷移の輪郭に
    // 交差し (平行四辺形との 2 つの交点が同じ線分に入り)、両端の画素が灯っていなければ下の画素を灯す。
    let scan = lit.clone();
    for &(a0, b0, a1, b1, c0, c1) in &paras {
        let imin = floor_div(a0.min(a1).wrapping_sub(32), 64).wrapping_sub(1);
        let imax = floor_div(c0.max(c1).wrapping_sub(32), 64).wrapping_add(1);
        // 輪郭の 4 辺: (a0,b0)->(a1,b1) 左、(a1,b1)->(c1,b1) 上、(c1,b1)->(c0,b0) 右、(c0,b0)->(a0,b0) 底
        let edges = [(a0, b0, a1, b1), (a1, b1, c1, b1), (c1, b1, c0, b0), (c0, b0, a0, b0)];
        for i in imin..=imax {
            let x = 64i64.wrapping_mul(i).wrapping_add(32);
            // 各辺との交点の y (分子, 分母。分母は正に揃える)
            let mut crossings: Vec<(i128, i128)> = Vec::new();
            for &(ex1, ey1, ex2, ey2) in &edges {
                let (lo_x, hi_x) = if ex1 < ex2 { (ex1, ex2) } else { (ex2, ex1) };
                if ex1 == ex2 || x < lo_x || x > hi_x {
                    continue;
                }
                // y = ey1 + (x - ex1) (ey2 - ey1) / (ex2 - ex1) を分子/分母で
                let mut num = i128::from(ey1).wrapping_mul(i128::from(ex2.wrapping_sub(ex1))).wrapping_add(i128::from(x.wrapping_sub(ex1)).wrapping_mul(i128::from(ey2.wrapping_sub(ey1))));
                let mut den = i128::from(ex2.wrapping_sub(ex1));
                if den < 0 {
                    num = num.wrapping_neg();
                    den = den.wrapping_neg();
                }
                if den != 0 {
                    crossings.push((num, den));
                }
            }
            if crossings.len() < 2 {
                continue;
            }
            // 最小と最大の交点
            let Some(&first) = crossings.first() else { continue };
            let (mut lo, mut hi) = (first, first);
            for &c in crossings.iter().skip(1) {
                if c.0.wrapping_mul(lo.1) < lo.0.wrapping_mul(c.1) {
                    lo = c;
                }
                if c.0.wrapping_mul(hi.1) > hi.0.wrapping_mul(c.1) {
                    hi = c;
                }
            }
            // lo の入る線分: 64 jj + 32 <= lo < 64 jj + 96 なる jj
            // jj = floor((lo - 32) / 64)
            let jj_num = lo.0.wrapping_sub(32i128.wrapping_mul(lo.1));
            let jj_den = 64i128.wrapping_mul(lo.1);
            let jj128 = floor_div(jj_num, jj_den);
            if jj128 < i128::from(i64::MIN) || jj128 > i128::from(i64::MAX) {
                continue;
            }
            let Ok(jj) = i64::try_from(jj128) else { continue };
            // hi <= 64 jj + 96 か (両方の交点が同じ線分に入るか)
            let rhs = i128::from(64i64.wrapping_mul(jj).wrapping_add(96));
            if hi.0 > rhs.wrapping_mul(hi.1) {
                continue;
            }
            // 両端の画素が走査線で灯っていなければ下を灯す
            if !scan.contains(&(i, jj)) && !scan.contains(&(i, jj.wrapping_add(1))) {
                lit.insert((i, jj));
            }
        }
    }
    Some(lit)
}

/// グリフの画素とその値 (mono なら 1): 太字の合成は各画素に左の隣の値を足す (ただし 1 まで)。
///
/// # 契約
/// - 後: 灯る画素と値の写し @test(sake::guests gdidraw::the_default_host_matches_windows)
pub(super) fn pixels_mono(z: &Scale, rs: &[(i64, i64, i64, i64)]) -> Option<sake_ordered::BTreeMap<(i64, i64), i64>> {
    let mut v = sake_ordered::BTreeMap::new();
    for (i, j) in samples(z, rs, 1)? {
        v.insert((i, j), 1i64);
    }
    if !z.asked.bold {
        return Some(v);
    }
    let mut b = sake_ordered::BTreeMap::new();
    for (&(i, j), &n) in &v {
        for p in [(i, j), (i.wrapping_add(1), j)] {
            let e = b.entry(p).or_insert(0i64);
            *e = e.wrapping_add(n).min(1);
        }
    }
    Some(b)
}
