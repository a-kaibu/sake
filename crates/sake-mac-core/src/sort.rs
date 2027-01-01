//! `qsort` の順序: 比較と入れ替えを一つずつ求める状態の機械。要素もゲストのメモリも知らず、番号だけを扱う。
//!
//! アルゴリズムは BSD の libc の形 (Bentley と McIlroy の "Engineering a Sort Function"): 7 個までは挿入整列、軸は 3 個
//! (40 個を超えたら 9 個) の中央値、軸と等しい要素は両端に寄せ、一度も入れ替えなければ挿入整列を試す。比較関数が呼ばれる順と
//! 組は macOS の答え (kikizake の組 `dynamic`) と同じ。分割は小さい方を先に整列し、深さ (全体の個数の二進対数の二倍) が尽きた区間はヒープ整列にする。

mod heap;
mod partition;

use core::cmp::Ordering;

use heap::Heaping;
use partition::{Run, Scan};

/// 次にしてほしいこと。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Request {
    /// 二つの要素を比べて、次の [`Sort::step`] に結果を渡す。
    Compare(usize, usize),
    /// 二つの要素を入れ替える。
    Swap(usize, usize),
    /// 並び終えた。
    Done,
    /// 要素を脇へ写す。
    Keep(usize),
    /// 要素 `from` を `to` へ写す。
    Move {
        /// 写す元。
        from: usize,
        /// 写す先。
        to: usize,
    },
    /// 脇の要素を `to` へ写す。
    Put(usize),
    /// 脇の要素と要素を比べて、次の [`Sort::step`] に結果を渡す。
    CompareKept(usize),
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
    /// ヒープ整列の途中。
    Heap(Heaping),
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
#[derive(Clone, Debug)]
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
        // (深さの上限は、個数の二進対数の二倍)
        let depth = usize::BITS.saturating_sub(count.leading_zeros()).saturating_sub(1).saturating_mul(2);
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
            State::Heap(heaping) => return self.heap(heaping, answer),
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

    const fn start(&mut self) -> Option<Request> {
        let Span { first, count, depth } = self.span;
        let Some(depth) = depth.checked_sub(1) else {
            self.state = State::Heap(Self::build(count, count.wrapping_div(2)));
            return None;
        };
        self.span.depth = depth;
        if count <= 7 {
            self.insert(usize::MAX);
            return None;
        }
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

}

#[cfg(test)]
mod tests;
