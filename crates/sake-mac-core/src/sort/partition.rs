//! 軸で分けて、等しい要素を中へ戻し、二つの区間にする。

use core::cmp::Ordering;

use super::{Request, Sort, Span, State};

/// 両端に寄せた等しい要素を中へ戻す入れ替えの残り。
#[derive(Clone, Copy, Debug)]
pub(super) struct Run {
    pub(super) from: usize,
    pub(super) to: usize,
    pub(super) left: usize,
}

/// 軸で分けるときの、直前の求めの後にすること。
#[derive(Clone, Copy, Debug)]
pub(super) enum Scan {
    /// 軸を先頭に移した後。
    Begin,
    /// 下から、軸より大きい要素を探す。
    Up,
    GotUp,
    /// 上から、軸より小さい要素を探す。
    Down,
    GotDown,
    /// 二つの探しが止まった後。
    Crossed,
}

impl Sort {
    /// 軸 (区間の先頭) より小さい要素と大きい要素に分ける。
    pub(super) fn partition(&mut self, scan: Scan, answer: Ordering) -> Option<Request> {
        let pivot = self.span.first;
        match scan {
            Scan::Begin => {
                self.equal_low = pivot.saturating_add(1);
                self.next = self.equal_low;
                self.last = self.end().saturating_sub(1);
                self.equal_high = self.last;
                self.swapped = false;
                self.state = State::Partition(Scan::Up);
            }
            Scan::Up => {
                if self.next <= self.last {
                    self.state = State::Partition(Scan::GotUp);
                    return Some(Request::Compare(self.next, pivot));
                }
                self.state = State::Partition(Scan::Down);
            }
            Scan::GotUp => match answer {
                Ordering::Greater => self.state = State::Partition(Scan::Down),
                Ordering::Equal => {
                    let swap = Request::Swap(self.equal_low, self.next);
                    self.swapped = true;
                    self.equal_low = self.equal_low.saturating_add(1);
                    self.next = self.next.saturating_add(1);
                    self.state = State::Partition(Scan::Up);
                    return Some(swap);
                }
                Ordering::Less => {
                    self.next = self.next.saturating_add(1);
                    self.state = State::Partition(Scan::Up);
                }
            },
            Scan::Down => {
                if self.next <= self.last {
                    self.state = State::Partition(Scan::GotDown);
                    return Some(Request::Compare(self.last, pivot));
                }
                self.state = State::Partition(Scan::Crossed);
            }
            Scan::GotDown => match answer {
                Ordering::Less => self.state = State::Partition(Scan::Crossed),
                Ordering::Equal => {
                    let swap = Request::Swap(self.last, self.equal_high);
                    self.swapped = true;
                    self.equal_high = self.equal_high.saturating_sub(1);
                    self.last = self.last.saturating_sub(1);
                    self.state = State::Partition(Scan::Down);
                    return Some(swap);
                }
                Ordering::Greater => {
                    self.last = self.last.saturating_sub(1);
                    self.state = State::Partition(Scan::Down);
                }
            },
            Scan::Crossed => {
                if self.next > self.last {
                    let left = self.equal_low.saturating_sub(pivot).min(self.next.saturating_sub(self.equal_low));
                    self.state = State::Low(Run { from: pivot, to: self.next.saturating_sub(left), left });
                } else {
                    let swap = Request::Swap(self.next, self.last);
                    self.swapped = true;
                    self.next = self.next.saturating_add(1);
                    self.last = self.last.saturating_sub(1);
                    self.state = State::Partition(Scan::Up);
                    return Some(swap);
                }
            }
        }
        None
    }

    /// 等しい要素の塊を一つずつ入れ替える。
    pub(super) fn put_back(&mut self, Run { from, to, left }: Run, low: bool) -> Option<Request> {
        if let Some(left) = left.checked_sub(1) {
            let rest = Run { from: from.saturating_add(1), to: to.saturating_add(1), left };
            self.state = if low { State::Low(rest) } else { State::High(rest) };
            return Some(Request::Swap(from, to));
        }
        if low {
            let end = self.end();
            let left = self.equal_high.saturating_sub(self.last).min(end.saturating_sub(self.equal_high).saturating_sub(1));
            self.state = State::High(Run { from: self.next, to: end.saturating_sub(left), left });
        } else {
            self.state = State::Check;
        }
        None
    }

    /// 二つの区間の小さい方を先に整列する (同じ大きさなら軸より小さい方)。
    pub(super) fn split(&mut self) {
        let Span { first, depth, .. } = self.span;
        let below = Span { first, count: self.next.saturating_sub(self.equal_low), depth };
        let above_count = self.equal_high.saturating_sub(self.last);
        let above = Span { first: self.end().saturating_sub(above_count), count: above_count, depth };
        let (sooner, rest) = if below.count <= above.count { (below, above) } else { (above, below) };
        if rest.count > 1 {
            self.later.push(rest);
        }
        if sooner.count > 1 {
            self.span = sooner;
            self.state = State::Start;
        } else {
            self.state = State::Next;
        }
    }
}
