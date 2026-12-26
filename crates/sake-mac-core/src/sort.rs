//! `qsort` の順序: 比較と入れ替えを一つずつ求める状態の機械。要素もゲストのメモリも知らず、番号だけを扱う。
//!
//! アルゴリズムは BSD の libc の形 (Bentley と McIlroy の "Engineering a Sort Function"): 7 個までは挿入整列、軸は 3 個
//! (40 個を超えたら 9 個) の中央値、軸と等しい要素は両端に寄せ、一度も入れ替えなければ挿入整列を試す。比較関数が呼ばれる順と
//! 組は macOS の答え (kikizake の組 `dynamic`) と同じ。分割は小さい方を先に整列し、深さ (全体の個数の二進対数の二倍) が尽きた区間はヒープ整列にする。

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

/// ヒープ整列の位置。`parent` と `child` は区間の中の 1 からの番号、`size` はヒープの大きさ。
#[derive(Clone, Copy, Debug)]
struct Node {
    size: usize,
    parent: usize,
    child: usize,
}

/// ヒープ整列の、直前の求めの後にすること。
#[derive(Clone, Copy, Debug)]
enum Heaping {
    /// `root` から下を直してヒープを作る。
    Build { root: usize, node: Node },
    BuildGotChildren { root: usize, node: Node },
    BuildChild { root: usize, node: Node },
    BuildGotParent { root: usize, node: Node },
    /// 一番大きい要素を末尾へ出す。
    Select(usize),
    Kept(Node),
    /// 空いた所を下へ送る。
    Down(Node),
    GotDown(Node),
    Fill(Node),
    /// 脇の要素を上へ戻す。
    Up(Node),
    GotUp(Node),
    Lowered(Node),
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

    /// `root` から作る。作り終えていれば、大きい順に出し始める。
    const fn build(size: usize, root: usize) -> Heaping {
        if root == 0 {
            Heaping::Select(size)
        } else {
            Heaping::Build { root, node: Node { size, parent: root, child: 0 } }
        }
    }

    /// 区間の 1 からの番号を、全体の番号にする。
    const fn element(&self, node: usize) -> usize {
        self.span.first.saturating_add(node).saturating_sub(1)
    }

    /// 二つの子があれば比べる。
    const fn children(&self, Node { child, .. }: Node) -> Request {
        Request::Compare(self.element(child), self.element(child.saturating_add(1)))
    }

    /// ヒープ整列を一つ進める。
    const fn heap(&mut self, heaping: Heaping, answer: Ordering) -> Option<Request> {
        let next = match heaping {
            Heaping::Build { root, node } => {
                let child = node.parent.saturating_mul(2);
                let node = Node { child, ..node };
                if child > node.size {
                    Self::build(node.size, root.saturating_sub(1))
                } else if child < node.size {
                    self.state = State::Heap(Heaping::BuildGotChildren { root, node });
                    return Some(self.children(node));
                } else {
                    Heaping::BuildChild { root, node }
                }
            }
            Heaping::BuildGotChildren { root, node } => {
                let child = if matches!(answer, Ordering::Less) { node.child.saturating_add(1) } else { node.child };
                Heaping::BuildChild { root, node: Node { child, ..node } }
            }
            Heaping::BuildChild { root, node } => {
                self.state = State::Heap(Heaping::BuildGotParent { root, node });
                return Some(Request::Compare(self.element(node.child), self.element(node.parent)));
            }
            Heaping::BuildGotParent { root, node } => {
                if matches!(answer, Ordering::Greater) {
                    self.state = State::Heap(Heaping::Build { root, node: Node { parent: node.child, ..node } });
                    return Some(Request::Swap(self.element(node.parent), self.element(node.child)));
                }
                Self::build(node.size, root.saturating_sub(1))
            }
            Heaping::Select(size) => {
                if size <= 1 {
                    self.state = State::Next;
                    return None;
                }
                self.state = State::Heap(Heaping::Kept(Node { size, parent: 1, child: 0 }));
                return Some(Request::Keep(self.element(size)));
            }
            Heaping::Kept(node) => {
                let (from, to) = (self.element(1), self.element(node.size));
                self.state = State::Heap(Heaping::Down(Node { size: node.size.saturating_sub(1), ..node }));
                return Some(Request::Move { from, to });
            }
            Heaping::Down(node) => {
                let child = node.parent.saturating_mul(2);
                let node = Node { child, ..node };
                if child > node.size {
                    Heaping::Up(Node { child: node.parent, ..node })
                } else if child < node.size {
                    self.state = State::Heap(Heaping::GotDown(node));
                    return Some(self.children(node));
                } else {
                    Heaping::Fill(node)
                }
            }
            Heaping::GotDown(node) => {
                let child = if matches!(answer, Ordering::Less) { node.child.saturating_add(1) } else { node.child };
                Heaping::Fill(Node { child, ..node })
            }
            Heaping::Fill(node) => {
                let (from, to) = (self.element(node.child), self.element(node.parent));
                self.state = State::Heap(Heaping::Down(Node { parent: node.child, ..node }));
                return Some(Request::Move { from, to });
            }
            // (ここから `child` は脇の要素を置く所、`parent` はその上)
            Heaping::Up(node) => {
                if node.child == 1 {
                    self.state = State::Heap(Heaping::Select(node.size));
                    return Some(Request::Put(self.element(node.child)));
                }
                let parent = node.child.wrapping_div(2);
                self.state = State::Heap(Heaping::GotUp(Node { parent, ..node }));
                return Some(Request::CompareKept(self.element(parent)));
            }
            Heaping::GotUp(node) => {
                if matches!(answer, Ordering::Less) {
                    self.state = State::Heap(Heaping::Select(node.size));
                    return Some(Request::Put(self.element(node.child)));
                }
                Heaping::Lowered(node)
            }
            Heaping::Lowered(node) => {
                let (from, to) = (self.element(node.parent), self.element(node.child));
                self.state = State::Heap(Heaping::Up(Node { child: node.parent, ..node }));
                return Some(Request::Move { from, to });
            }
        };
        self.state = State::Heap(next);
        None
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

    /// 二つの区間の小さい方を先に整列する (同じ大きさなら軸より小さい方)。
    fn split(&mut self) {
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

#[cfg(test)]
mod tests;
