//! 長方形の集まりの演算。全ての長方形の上下の辺の位置で帯に分け、帯の中では横の区間を重なりも接しも無いように並べ、
//! 同じ区間の続く帯は縦に繋げる (y-x banded)。同じ点の集まりはいつも同じ並びになる。GDI の領域と X の領域が同じ演算を使う。

use sake_num::{Absent, OrAbsent as _};

use crate::Rect;

/// 二つの点の集まりから、残す点。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Keep {
    /// どちらかにある点。
    Either,
    /// 両方にある点。
    Both,
    /// 一つ目だけにある点。
    First,
    /// 片方だけにある点。
    One,
}

/// 区間を左から並べ、空を落とし、重なるか接するものを繋げる。
#[must_use]
pub fn joined<T: Copy + Ord>(mut spans: Vec<(T, T)>) -> Vec<(T, T)> {
    spans.sort_unstable();
    let mut out: Vec<(T, T)> = Vec::with_capacity(spans.len());
    for (left, right) in spans {
        if right <= left {
            continue;
        }
        match out.last_mut() {
            Some(last) if left <= last.1 => last.1 = last.1.max(right),
            Some(_) | None => out.push((left, right)),
        }
    }
    out
}

/// 和。二つの並んだ区間列を一度だけ前へ読む。
fn either<T: Copy + Ord>(a: &[(T, T)], b: &[(T, T)]) -> Vec<(T, T)> {
    joined([a, b].concat())
}

/// 重なり。二つのカーソルを、終わりの早い側から前へ進める。
fn both<T: Copy + Ord>(a: &[(T, T)], b: &[(T, T)]) -> Vec<(T, T)> {
    let mut out = Vec::new();
    let (mut i, mut j) = (0_usize, 0_usize);
    while let (Some(&(al, ar)), Some(&(bl, br))) = (a.get(i), b.get(j)) {
        let (left, right) = (al.max(bl), ar.min(br));
        if left < right {
            out.push((left, right));
        }
        if ar <= br {
            i = i.saturating_add(1);
        } else {
            j = j.saturating_add(1);
        }
    }
    out
}

/// 差。`b` の区間は `a` を左から右へ追い越さないので、両方の列を一度だけ読む。
fn first_only<T: Copy + Ord>(a: &[(T, T)], b: &[(T, T)]) -> Vec<(T, T)> {
    let mut out = Vec::new();
    let mut j = 0_usize;
    for &(al, ar) in a {
        let mut left = al;
        while b.get(j).is_some_and(|run| run.1 <= left) {
            j = j.saturating_add(1);
        }
        while let Some(&(bl, br)) = b.get(j) {
            if bl >= ar {
                break;
            }
            if left < bl {
                out.push((left, bl));
            }
            left = left.max(br);
            if br >= ar {
                break;
            }
            j = j.saturating_add(1);
        }
        if left < ar {
            out.push((left, ar));
        }
    }
    out
}

/// 一つの帯の区間の演算。`a`・`b` は左の昇順で、重ならず、接しない。
fn runs_of<T: Copy + Ord>(a: &[(T, T)], b: &[(T, T)], keep: Keep) -> Vec<(T, T)> {
    match keep {
        Keep::Either => either(a, b),
        Keep::Both => both(a, b),
        Keep::First => first_only(a, b),
        Keep::One => either(&first_only(a, b), &first_only(b, a)),
    }
}

/// 一つの入力の長方形を、下へ進む帯に合わせて保つ器。長方形は上の辺の順に一度だけ読み、帯ごとに全部を調べ直さない。
struct Cursor<T> {
    /// 上の辺の順の、空でない長方形。
    rects: Vec<Rect<T>>,
    /// まだ入れていない最初の長方形。
    next: usize,
    /// 今の帯にかかる長方形。
    active: Vec<Rect<T>>,
}

impl<T: Copy + Ord> Cursor<T> {
    fn new(rects: &[Rect<T>]) -> Cursor<T> {
        let mut rects: Vec<Rect<T>> = rects.iter().copied().filter(|rect| !rect.is_empty()).collect();
        rects.sort_by_key(|rect| (rect.top, rect.bottom, rect.left, rect.right));
        Cursor { rects, next: 0, active: Vec::new() }
    }

    /// 上の辺が `y` の帯の横の区間。`y` は呼ぶたびに大きくする。
    fn runs(&mut self, y: T) -> Vec<(T, T)> {
        self.active.retain(|rect| rect.bottom > y);
        while let Some(rect) = self.rects.get(self.next).copied() {
            if rect.top > y {
                break;
            }
            if rect.bottom > y {
                self.active.push(rect);
            }
            self.next = self.next.saturating_add(1);
        }
        joined(self.active.iter().map(|rect| (rect.left, rect.right)).collect())
    }
}

/// `first` の長方形の点と `second` の長方形の点から `keep` の点を残した、帯の形の長方形 (上から下へ、同じ上なら左から右へ)。
/// 入力の長方形は重なってよく、空のものは数えない。
#[must_use]
pub fn combine<T: Copy + Ord>(first: &[Rect<T>], second: &[Rect<T>], keep: Keep) -> Vec<Rect<T>> {
    let mut levels: Vec<T> = Vec::new();
    for rect in first.iter().chain(second) {
        levels.push(rect.top);
        levels.push(rect.bottom);
    }
    levels.sort_unstable();
    levels.dedup();
    let (mut first, mut second) = (Cursor::new(first), Cursor::new(second));
    // 続いている帯の上の辺と区間。
    let mut open: Option<(T, Vec<(T, T)>)> = None;
    let mut out = Vec::new();
    let last = levels.len().saturating_sub(1);
    for (at, &y) in levels.iter().enumerate() {
        // 一番下の辺より下には何も無い。
        let runs = if at == last { Vec::new() } else { runs_of(&first.runs(y), &second.runs(y), keep) };
        if open.as_ref().map(|(_, open)| open.as_slice()).absent(Absent::Empty, &[]) == runs.as_slice() {
            continue;
        }
        if let Some((top, closed)) = open.take() {
            for (left, right) in closed {
                out.push(Rect { left, top, right, bottom: y });
            }
        }
        if !runs.is_empty() {
            open = Some((y, runs));
        }
    }
    out
}
