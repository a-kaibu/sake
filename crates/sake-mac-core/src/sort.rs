//! `qsort` の順序: 比較と入れ替えを一つずつ求める状態の機械。要素もゲストのメモリも知らず、番号だけを扱う。
//!
//! アルゴリズムは BSD の libc の形 (Bentley と McIlroy の "Engineering a Sort Function"): 7 個までは挿入整列、軸は 3 個
//! (40 個を超えたら 9 個) の中央値、軸と等しい要素は両端に寄せ、一度も入れ替えなければ挿入整列を試す。比較関数が呼ばれる順と
//! 組は macOS の答え (kikizake の組 `dynamic`) と同じ。深さが尽きたときの形は確かめていない。

use core::cmp::Ordering;

/// 次にしてほしいこと。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Request {
    /// 二つの要素を比べて、次の [`Sort::step`] に結果を渡す。
    Compare(usize, usize),
    /// 二つの要素を入れ替える。
    Swap(usize, usize),
    /// 並び終えた。
    Done,
    /// 分割が深くなりすぎた (確かめていない)。
    TooDeep,
}

/// 整列する区間。
#[derive(Clone, Copy, Debug, Default)]
struct Span {
    first: usize,
    count: usize,
    depth: u32,
}

/// 三つの番号。
#[derive(Clone, Copy, Debug, Default)]
struct Three {
    a: usize,
    b: usize,
    c: usize,
}

/// 中央値を求めた後にすること。
#[derive(Clone, Copy, Debug)]
enum Median {
    Low,
    Middle,
    High,
    Pivot,
}

/// 挿入整列の位置。`limit` を超えて入れ替えたら、やめて分割の続きへ戻る。
#[derive(Clone, Copy, Debug)]
struct Insertion {
    at: usize,
    place: usize,
    swaps: usize,
    limit: usize,
}

/// 両端に寄せた等しい要素を中へ戻す入れ替えの残り。
#[derive(Clone, Copy, Debug)]
struct Run {
    from: usize,
    to: usize,
    left: usize,
}

/// 軸で分けるときの、直前の求めの後にすること。
#[derive(Clone, Copy, Debug)]
enum Scan {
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

/// 直前の求めの後にすること。`Got` の付くものは比較の結果を受け取る。
#[derive(Clone, Copy, Debug)]
enum State {
    /// 区間を始める。
    Start,
    /// 中央値の `a` と `b` の比較の結果。
    GotFirst(Median, Three),
    /// `b` と `c` の比較の結果。
    GotSecond(Median, Three, Ordering),
    /// `a` と `c` の比較の結果: 小さければ `less`、他は `other` が中央値。
    GotThird {
        which: Median,
        less: usize,
        other: usize,
    },
    /// 軸で分けている途中。
    Partition(Scan),
    /// 両端の等しい要素を中へ戻す入れ替え (下の分の後に上の分)。
    Low(Run),
    High(Run),
    Check,
    /// 挿入整列の一歩。
    Insert(Insertion),
    GotInsert(Insertion),
    Moved(Insertion),
    /// 二つの区間に分ける。
    Split,
    /// 次の区間へ。
    Next,
}

/// 整列の途中。
#[derive(Debug)]
pub struct Sort {
    span: Span,
    later: Vec<Span>,
    state: State,
    low: usize,
    middle: usize,
    high: usize,
    equal_low: usize,
    next: usize,
    last: usize,
    equal_high: usize,
    swapped: bool,
}

impl Sort {
    /// `count` 個の要素の整列を始める。
    #[must_use]
    pub const fn new(count: usize) -> Sort {
        // (深さの上限は、個数のビット数の二倍)
        let depth = usize::BITS.saturating_sub(count.leading_zeros()).saturating_mul(2);
        let span = Span { first: 0, count, depth };
        Sort { span, later: Vec::new(), state: State::Start, low: 0, middle: 0, high: 0, equal_low: 0, next: 0, last: 0, equal_high: 0, swapped: false }
    }

    /// 次の求め。`answer` は、直前の求めが [`Request::Compare`] ならその結果 (他の時は使わない)。
    ///
    /// # 契約
    /// - 後: 求めのとおりに比べて入れ替えれば、`Done` の時に要素は順に並び、比べる組と順は BSD の `qsort` と同じ @test(the_requests_are_those_of_the_recursive_sort)
    pub fn step(&mut self, answer: Ordering) -> Request {
        loop {
            if let Some(request) = self.advance(answer) {
                return request;
            }
        }
    }

    const fn end(&self) -> usize {
        self.span.first.saturating_add(self.span.count)
    }

    const fn median(&mut self, which: Median, three: Three) -> Request {
        self.state = State::GotFirst(which, three);
        Request::Compare(three.a, three.b)
    }

    /// 挿入整列を始める。
    const fn insert(&mut self, limit: usize) {
        let at = self.span.first.saturating_add(1);
        self.state = State::Insert(Insertion { at, place: at, swaps: 0, limit });
    }

    /// 状態を一つ進める。求めがあれば返す。
    fn advance(&mut self, answer: Ordering) -> Option<Request> {
        let state = self.state;
        match state {
            State::Start => return self.start(),
            State::GotFirst(which, three) => {
                self.state = State::GotSecond(which, three, answer);
                return Some(Request::Compare(three.b, three.c));
            }
            State::GotSecond(which, Three { a, b, c }, first) => {
                let ascending = first == Ordering::Less;
                let middle = if ascending { answer == Ordering::Less } else { answer == Ordering::Greater };
                if middle {
                    return self.chosen(which, b);
                }
                let (less, other) = if ascending { (c, a) } else { (a, c) };
                self.state = State::GotThird { which, less, other };
                return Some(Request::Compare(a, c));
            }
            State::GotThird { which, less, other } => return self.chosen(which, if answer == Ordering::Less { less } else { other }),
            State::Partition(scan) => return self.partition(scan, answer),
            State::Low(run) => return self.put_back(run, true),
            State::High(run) => return self.put_back(run, false),
            State::Check => self.check(),
            State::Insert(insertion) => return self.inserting(insertion),
            State::GotInsert(insertion) => {
                if answer == Ordering::Greater {
                    self.state = State::Moved(insertion);
                    return Some(Request::Swap(insertion.place, insertion.place.saturating_sub(1)));
                }
                self.next_element(insertion);
            }
            State::Moved(Insertion { at, place, swaps, limit }) => {
                let insertion = Insertion { at, place: place.saturating_sub(1), swaps: swaps.saturating_add(1), limit };
                if insertion.swaps > limit {
                    self.state = State::Split;
                } else {
                    self.state = State::Insert(insertion);
                }
            }
            State::Split => self.split(),
            State::Next => match self.later.pop() {
                Some(span) => {
                    self.span = span;
                    self.state = State::Start;
                }
                None => return Some(Request::Done),
            },
        }
        None
    }

    /// 両端を戻した後: 一度も入れ替えなかったら、少ない入れ替えで並ぶか試す。
    const fn check(&mut self) {
        if self.swapped {
            self.state = State::Split;
        } else {
            let limit = self.span.count.wrapping_div(4).saturating_add(1);
            self.insert(limit);
        }
    }

    fn start(&mut self) -> Option<Request> {
        let Span { first, count, depth } = self.span;
        if count <= 7 {
            self.insert(usize::MAX);
            return None;
        }
        let Some(depth) = depth.checked_sub(1).filter(|depth| *depth > 0) else {
            return Some(Request::TooDeep);
        };
        self.span.depth = depth;
        self.low = first;
        self.middle = first.saturating_add(count.wrapping_div(2));
        self.high = self.end().saturating_sub(1);
        if count > 40 {
            let gap = count.wrapping_div(8);
            let three = Three { a: self.low, b: self.low.saturating_add(gap), c: self.low.saturating_add(gap.saturating_mul(2)) };
            Some(self.median(Median::Low, three))
        } else {
            Some(self.median(Median::Pivot, Three { a: self.low, b: self.middle, c: self.high }))
        }
    }

    /// 中央値 `index` が決まった。
    const fn chosen(&mut self, which: Median, index: usize) -> Option<Request> {
        let gap = self.span.count.wrapping_div(8);
        Some(match which {
            Median::Low => {
                self.low = index;
                let three = Three { a: self.middle.saturating_sub(gap), b: self.middle, c: self.middle.saturating_add(gap) };
                self.median(Median::Middle, three)
            }
            Median::Middle => {
                self.middle = index;
                let three = Three { a: self.high.saturating_sub(gap.saturating_mul(2)), b: self.high.saturating_sub(gap), c: self.high };
                self.median(Median::High, three)
            }
            Median::High => {
                self.high = index;
                self.median(Median::Pivot, Three { a: self.low, b: self.middle, c: self.high })
            }
            Median::Pivot => {
                self.state = State::Partition(Scan::Begin);
                Request::Swap(self.span.first, index)
            }
        })
    }

    /// 軸 (区間の先頭) より小さい要素と大きい要素に分ける。
    fn partition(&mut self, scan: Scan, answer: Ordering) -> Option<Request> {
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
    fn put_back(&mut self, Run { from, to, left }: Run, low: bool) -> Option<Request> {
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

    const fn inserting(&mut self, insertion: Insertion) -> Option<Request> {
        if insertion.at >= self.end() {
            self.state = State::Next;
            return None;
        }
        if insertion.place > self.span.first {
            self.state = State::GotInsert(insertion);
            return Some(Request::Compare(insertion.place.saturating_sub(1), insertion.place));
        }
        self.next_element(insertion);
        None
    }

    const fn next_element(&mut self, Insertion { at, swaps, limit, .. }: Insertion) {
        let at = at.saturating_add(1);
        self.state = State::Insert(Insertion { at, place: at, swaps, limit });
    }

    /// 軸より小さい区間を先に、大きい区間を後に整列する。
    fn split(&mut self) {
        let Span { first, depth, .. } = self.span;
        let left = self.next.saturating_sub(self.equal_low);
        let right = self.equal_high.saturating_sub(self.last);
        if right > 1 {
            let rest = Span { first: self.end().saturating_sub(right), count: right, depth };
            self.later.push(rest);
        }
        if left > 1 {
            self.span = Span { first, count: left, depth };
            self.state = State::Start;
        } else {
            self.state = State::Next;
        }
    }
}

#[cfg(test)]
mod tests;
