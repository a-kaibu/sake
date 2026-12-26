//! 長方形の集まり。X サーバーと同じ、上から下の帯に分け、帯の中は左から右に並べた形 (y-x banded) で持つ。同じ点の集まりは
//! いつも同じ並びになるので、`Expose` の長方形の並びが Xorg と一致する。

use sake_geom::Rect;

/// 点の集まり。
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Region(Vec<Rect<i32>>);

/// 帯の中の、横の区間の並び (左から右、重ならず、接しない)。
type Runs = Vec<(i32, i32)>;

/// `set` の長方形のうち、帯 `top..bottom` を覆うものの横の区間。
fn runs(set: &[Rect<i32>], top: i32) -> Runs {
    let mut found = Vec::new();
    for rect in set {
        if rect.top <= top && top < rect.bottom {
            found.push((rect.left, rect.right));
        }
    }
    found
}

/// 二つの区間の並びを、`keep(左にあるか, 右にあるか)` の点だけにする。
fn combine(first: &Runs, second: &Runs, keep: fn(bool, bool) -> bool) -> Runs {
    let mut edges: Vec<i32> = Vec::new();
    for runs in [first, second] {
        for &(left, right) in runs {
            edges.push(left);
            edges.push(right);
        }
    }
    edges.sort_unstable();
    edges.dedup();
    let inside = |runs: &Runs, at: i32| runs.iter().any(|&(left, right)| left <= at && at < right);
    let mut kept: Runs = Vec::new();
    for pair in edges.windows(2) {
        let &[left, right] = pair else { continue };
        if !keep(inside(first, left), inside(second, left)) {
            continue;
        }
        match kept.last_mut() {
            Some(last) if last.1 == left => last.1 = right,
            Some(_) | None => kept.push((left, right)),
        }
    }
    kept
}

impl Region {
    /// 長方形一つ。幅か高さが無ければ空。
    #[must_use]
    pub fn new(rect: Rect<i32>) -> Region {
        Region(if rect.left < rect.right && rect.top < rect.bottom { vec![rect] } else { Vec::new() })
    }

    /// 帯の順の長方形。
    #[must_use]
    pub fn rects(&self) -> &[Rect<i32>] {
        &self.0
    }

    /// 点が無いか。
    #[must_use]
    pub const fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    fn operate(&self, other: &Region, keep: fn(bool, bool) -> bool) -> Region {
        let mut levels: Vec<i32> = Vec::new();
        for rects in [&self.0, &other.0] {
            for rect in rects {
                levels.push(rect.top);
                levels.push(rect.bottom);
            }
        }
        levels.sort_unstable();
        levels.dedup();
        // (帯の上端, 下端, 区間)
        let mut bands: Vec<(i32, i32, Runs)> = Vec::new();
        for pair in levels.windows(2) {
            let &[top, bottom] = pair else { continue };
            let kept = combine(&runs(&self.0, top), &runs(&other.0, top), keep);
            if kept.is_empty() {
                continue;
            }
            match bands.last_mut() {
                Some(last) if last.1 == top && last.2 == kept => last.1 = bottom,
                Some(_) | None => bands.push((top, bottom, kept)),
            }
        }
        let mut rects = Vec::new();
        for (top, bottom, kept) in bands {
            for (left, right) in kept {
                rects.push(Rect { left, top, right, bottom });
            }
        }
        Region(rects)
    }

    /// どちらかにある点。
    #[must_use]
    pub fn union(&self, other: &Region) -> Region {
        self.operate(other, |first, second| first || second)
    }

    /// 両方にある点。
    #[must_use]
    pub fn intersection(&self, other: &Region) -> Region {
        self.operate(other, |first, second| first && second)
    }

    /// `other` に無い点。
    #[must_use]
    pub fn subtract(&self, other: &Region) -> Region {
        self.operate(other, |first, second| first && !second)
    }
}

#[cfg(test)]
mod tests;
