//! 枠の入れ子を木に集める記録器。
//!
//! 木の節は「根からの枠の連なり」ごとに一つで、同じ連なりに何度入っても同じ節に足す。節ごとに、
//! 含む時間 (内側の枠を含む)、入った回数、その節で実行したゲストの命令、含む確保の回数とバイト数を
//! 持つ。書き出し ([`Recorder::finish`]) で、内側の枠を除いた分 (自分だけの分) にする。

use core::num::NonZeroU64;
use std::collections::BTreeMap;

use crate::profile::{Meta, Names, Profile, Row};
use crate::{Frame, Meter, Open};

/// 記録器の時計 (単調に進む、ナノ秒)。
pub trait Clock {
    /// 今の時刻 (ナノ秒、単調)。
    ///
    /// # 契約
    /// - 前: なし
    /// - 後: 前に返した値より小さくない時刻 (ナノ秒) @test(nested_frames_add_up_to_their_parent)
    /// - 変える: self
    fn now_ns(&mut self) -> u64;
}

/// 確保の数え (プロセスの始めからの合計)。
pub trait Allocs {
    /// 今までの確保の回数とバイト数の合計 (解放は引かない)。
    ///
    /// # 契約
    /// - 前: なし
    /// - 後: 今までの確保の回数とバイト数の合計 (減らない) @test(allocations_are_charged_to_the_open_frames)
    fn totals(&self) -> Allocated;
}

/// 確保の回数とバイト数。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Allocated {
    /// 回数。
    pub count: u64,
    /// バイト数。
    pub bytes: u64,
}

impl Allocated {
    /// `self` から `earlier` までの増え (`earlier` の方が大きければ 0)。
    ///
    /// # 契約
    /// - 前: なし
    /// - 後: 欄ごとに `self` から `earlier` を引いた値 (下は 0) @test(allocations_are_charged_to_the_open_frames)
    #[must_use]
    pub const fn since(self, earlier: Allocated) -> Allocated {
        Allocated { count: self.count.saturating_sub(earlier.count), bytes: self.bytes.saturating_sub(earlier.bytes) }
    }

    /// 欄ごとの和 (上は飽和)。
    ///
    /// # 契約
    /// - 前: なし
    /// - 後: 欄ごとの和 (上は u64::MAX) @test(allocations_are_charged_to_the_open_frames)
    #[must_use]
    pub const fn plus(self, other: Allocated) -> Allocated {
        Allocated { count: self.count.saturating_add(other.count), bytes: self.bytes.saturating_add(other.bytes) }
    }
}

/// 確保を数えない。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct NoAllocs;

impl Allocs for NoAllocs {
    fn totals(&self) -> Allocated {
        Allocated::default()
    }
}

/// 木の節の番号 (0 が根)。
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
struct NodeId(usize);

/// 根。
const ROOT: NodeId = NodeId(0);

/// 木の節。
#[derive(Debug)]
struct Node {
    /// 枠 (根は `None`)。
    frame: Option<Frame>,
    /// 親 (根は自分)。
    parent: NodeId,
    children: BTreeMap<Frame, NodeId>,
    /// 内側の枠を含む時間。
    total_ns: u64,
    /// 入った回数。
    calls: u64,
    /// この節で実行したゲストの命令 (内側の枠を含まない)。
    steps: u64,
    /// 内側の枠を含む確保。
    allocated: Allocated,
}

impl Node {
    /// # 契約
    /// - 前: なし
    /// - 後: 親が `parent` の、何も数えていない枠 `frame` の節
    const fn new(frame: Option<Frame>, parent: NodeId) -> Node {
        Node { frame, parent, children: BTreeMap::new(), total_ns: 0, calls: 0, steps: 0, allocated: Allocated { count: 0, bytes: 0 } }
    }
}

/// 開いている枠。
#[derive(Clone, Copy, Debug)]
struct Opened {
    node: NodeId,
    start_ns: u64,
    start: Allocated,
}

/// 枠の入れ子を木に集める記録器。
#[derive(Debug)]
pub struct Recorder<C, A> {
    clock: C,
    allocs: A,
    nodes: Vec<Node>,
    stack: Vec<Opened>,
    sampling: Option<NonZeroU64>,
    /// 閉じ忘れた枠と、既に閉じた札の数。
    unbalanced: u64,
    /// 時計を読んだ回数。
    reads: u64,
    /// 一度時計を読む時間の見積もり (作ったときに測る)。
    read_cost_ns: u64,
    start_ns: u64,
    start: Allocated,
    names: Names,
}

/// 時計を読む時間を見積もるために読む回数。
const CALIBRATION_READS: u64 = 64;

impl<C: Clock, A: Allocs> Recorder<C, A> {
    /// 時計 `clock` と確保の数え `allocs` で記録を始める。`sampling` はゲストの呼び出しの連なりの
    /// 標本を取る命令の間隔 (取らないなら `None`)。
    ///
    /// # 契約
    /// - 前: なし
    /// - 後: 根だけの木で、今の時刻と確保の合計から数え始める記録器。時計を読む時間を見積もってある @test(nested_frames_add_up_to_their_parent)
    pub fn new(clock: C, allocs: A, sampling: Option<NonZeroU64>) -> Recorder<C, A> {
        let mut clock = clock;
        let first = clock.now_ns();
        let mut last = first;
        for _ in 1..CALIBRATION_READS {
            last = clock.now_ns();
        }
        let read_cost_ns = last.saturating_sub(first).checked_div(CALIBRATION_READS.saturating_sub(1)).unwrap_or(0);
        let start_ns = clock.now_ns();
        let start = allocs.totals();
        Recorder { clock, allocs, nodes: vec![Node::new(None, ROOT)], stack: Vec::new(), sampling, unbalanced: 0, reads: 0, read_cost_ns, start_ns, start, names: Names::default() }
    }

    /// 今いる節 (開いている一番内側の枠、無ければ根)。
    ///
    /// # 契約
    /// - 前: なし
    /// - 後: 開いている一番内側の枠の節、無ければ根
    fn current(&self) -> NodeId {
        self.stack.last().map_or(ROOT, |opened| opened.node)
    }

    /// 時計を読む (読んだ回数に数える)。
    ///
    /// # 契約
    /// - 前: なし
    /// - 後: 時計の今の時刻。読んだ回数を一つ増やす
    /// - 変える: self.clock, self.reads
    fn now(&mut self) -> u64 {
        self.reads = self.reads.saturating_add(1);
        self.clock.now_ns()
    }

    /// 節 `parent` の子の枠 `frame` の節 (無ければ作る)。
    ///
    /// # 契約
    /// - 前: なし
    /// - 後: 節 `parent` の子で枠が `frame` の節。無ければ作って親に結ぶ。`parent` が無ければ根
    /// - 変える: self.nodes
    fn child(&mut self, parent: NodeId, frame: Frame) -> NodeId {
        if let Some(found) = self.nodes.get(parent.0).and_then(|node| node.children.get(&frame)) {
            return *found;
        }
        let id = NodeId(self.nodes.len());
        let Some(node) = self.nodes.get_mut(parent.0) else { return ROOT };
        node.children.insert(frame, id);
        self.nodes.push(Node::new(Some(frame), parent));
        id
    }

    /// 一番内側の開いている枠を閉じ、時間と確保を足す。
    ///
    /// # 契約
    /// - 前: なし
    /// - 後: 開いている枠があれば一番内側を閉じ、開いてからの時間と確保をその節に足して `true`。無ければ `false`
    /// - 変える: self.clock, self.nodes, self.reads, self.stack
    fn close(&mut self) -> bool {
        let Some(opened) = self.stack.pop() else { return false };
        let now = self.now();
        let allocated = self.allocs.totals().since(opened.start);
        if let Some(node) = self.nodes.get_mut(opened.node.0) {
            node.total_ns = node.total_ns.saturating_add(now.saturating_sub(opened.start_ns));
            node.allocated = node.allocated.plus(allocated);
        }
        true
    }

    /// 開いている枠の深さ。
    ///
    /// # 契約
    /// - 前: なし
    /// - 後: 開いている枠の数 @test(an_unclosed_frame_is_closed_by_its_parent_and_counted)
    #[must_use]
    pub const fn depth(&self) -> usize {
        self.stack.len()
    }

    /// 記録を終え、開いている枠を全て閉じて (閉じ忘れに数える)、自分だけの分の行にする。
    ///
    /// # 契約
    /// - 前: なし
    /// - 後: 開いている枠を閉じ忘れとして閉じ、根から各節への枠の名前の連なりと、内側の枠を除いた時間・確保、入った回数・命令の数の行 (根は空の連なり、時間は記録の始めからの残り) @test(nested_frames_add_up_to_their_parent) @test(any_frame_sequence_keeps_time_and_steps)
    #[must_use]
    pub fn finish(mut self) -> Profile {
        while self.close() {
            self.unbalanced = self.unbalanced.saturating_add(1);
        }
        let end = self.now();
        let whole = self.allocs.totals().since(self.start);
        if let Some(root) = self.nodes.get_mut(ROOT.0) {
            root.total_ns = end.saturating_sub(self.start_ns);
            root.allocated = whole;
            root.calls = 1;
        }
        let mut rows = Vec::with_capacity(self.nodes.len());
        for (index, node) in self.nodes.iter().enumerate() {
            let (inner_ns, inner) = node.children.values().filter_map(|child| self.nodes.get(child.0)).fold((0u64, Allocated::default()), |(ns, allocated), child| (ns.saturating_add(child.total_ns), allocated.plus(child.allocated)));
            let own = node.allocated.since(inner);
            rows.push(Row { stack: self.path(NodeId(index)), self_ns: node.total_ns.saturating_sub(inner_ns), calls: node.calls, steps: node.steps, alloc_bytes: own.bytes, allocs: own.count });
        }
        let meta = Meta { unbalanced: self.unbalanced, clock_reads: self.reads, read_cost_ns: self.read_cost_ns, sampling: self.sampling };
        Profile { meta, rows }
    }

    /// 根から節 `id` までの枠の名前。
    ///
    /// # 契約
    /// - 前: なし
    /// - 後: 根から節 `id` までの枠の名前 (根は空)
    fn path(&self, id: NodeId) -> Vec<String> {
        let mut frames = Vec::new();
        let mut at = id;
        while let Some(node) = self.nodes.get(at.0) {
            let Some(frame) = node.frame else { break };
            frames.push(self.names.label(frame));
            if node.parent == at {
                break;
            }
            at = node.parent;
        }
        frames.reverse();
        frames
    }
}

impl<C: Clock, A: Allocs> Meter for Recorder<C, A> {
    fn enter(&mut self, frame: Frame) -> Open {
        let parent = self.current();
        let node = self.child(parent, frame);
        if let Some(entry) = self.nodes.get_mut(node.0) {
            entry.calls = entry.calls.saturating_add(1);
        }
        let start = self.allocs.totals();
        let start_ns = self.now();
        self.stack.push(Opened { node, start_ns, start });
        Open::at(self.stack.len())
    }

    fn leave(&mut self, open: Open) {
        let depth = open.depth();
        if depth == 0 || depth > self.stack.len() {
            self.unbalanced = self.unbalanced.saturating_add(1);
            return;
        }
        while self.stack.len() > depth {
            self.close();
            self.unbalanced = self.unbalanced.saturating_add(1);
        }
        self.close();
    }

    fn steps(&mut self, steps: u64) {
        let at = self.current();
        if let Some(node) = self.nodes.get_mut(at.0) {
            node.steps = node.steps.saturating_add(steps);
        }
    }

    fn sampling(&self) -> Option<NonZeroU64> {
        self.sampling
    }

    fn module(&mut self, name: &str, base: u32, size: u32) {
        self.names.module(name, base, size);
    }

    fn symbol(&mut self, addr: u32, name: &str) {
        self.names.symbol(addr, name);
    }
}
