//! 深さの尽きた区間のヒープ整列。

use core::cmp::Ordering;

use super::{Request, Sort, State};

/// ヒープ整列の位置。`parent` と `child` は区間の中の 1 からの番号、`size` はヒープの大きさ。
#[derive(Clone, Copy, Debug)]
pub(super) struct Node {
    pub(super) size: usize,
    pub(super) parent: usize,
    pub(super) child: usize,
}

/// ヒープ整列の、直前の求めの後にすること。
#[derive(Clone, Copy, Debug)]
pub(super) enum Heaping {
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

impl Sort {
    /// `root` から作る。作り終えていれば、大きい順に出し始める。
    pub(super) const fn build(size: usize, root: usize) -> Heaping {
        if root == 0 {
            Heaping::Select(size)
        } else {
            Heaping::Build { root, node: Node { size, parent: root, child: 0 } }
        }
    }

    /// 区間の 1 からの番号を、全体の番号にする。
    pub(super) const fn element(&self, node: usize) -> usize {
        self.span.first.saturating_add(node).saturating_sub(1)
    }

    /// 二つの子があれば比べる。
    pub(super) const fn children(&self, Node { child, .. }: Node) -> Request {
        Request::Compare(self.element(child), self.element(child.saturating_add(1)))
    }

    /// ヒープ整列を一つ進める。
    pub(super) const fn heap(&mut self, heaping: Heaping, answer: Ordering) -> Option<Request> {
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
}
