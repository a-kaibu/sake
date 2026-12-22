//! 枠の入れ子を木に集める記録器。
//!
//! 木の節は「根からの枠の連なり」ごとに一つで、同じ連なりに何度入っても同じ節に足す。節ごとに、
//! 含む時間 (内側の枠を含む)、入った回数、その節で実行したゲストの命令、含む確保の回数とバイト数を
//! 持つ。書き出し ([`Recorder::finish`]) で、内側の枠を除いた分 (自分だけの分) にする。
//!
//! 枠の他に、時系列の出来事 (上限 [`MAX_EVENTS`] まで、超えた分は数だけ)、翻訳したブロックの入口と段
//! ごとの呼び出し、実装していない import、実行全体の数を覚える。

use core::num::NonZeroU64;
use std::collections::BTreeMap;

use crate::capture::Capture;
use crate::event::{Event, Mark, Missing, Timed};
use crate::jit::{BlockRun, Tier};
use crate::profile::{BlockRow, Meta, Names, Profile, Row};
use crate::{Frame, Meter, Open};

/// 覚える出来事の上限 (超えた分は捨てて数える)。
pub const MAX_EVENTS: usize = 1 << 20;

/// 翻訳したブロックの入口と段ごとの数。
#[derive(Clone, Copy, Debug, Default)]
struct BlockStat {
    calls: u64,
    steps: u64,
    exits: [u64; 6],
}

/// 記録器の時計 (単調に進む、ナノ秒)。
pub trait Clock {
    /// 今の時刻 (ナノ秒、単調)。
    ///
    /// # 契約
    /// - 後: 前に返した値より小さくない時刻 (ナノ秒) @test(nested_frames_add_up_to_their_parent)
    /// - 変える: self
    ///
    /// 篩型で絞らない: 時刻は時計に応じた任意の値。単調 (減らない) は呼び出しをまたぐ性質で篩型には書けない
    #[flux_rs::spec(fn(&mut Self) -> u64)]
    fn now_ns(&mut self) -> u64;
}

/// 確保の数え (プロセスの始めからの合計)。
pub trait Allocs {
    /// 今までの確保の回数とバイト数の合計 (解放は引かない)。
    ///
    /// # 契約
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
    /// - 後: 欄ごとに `self` から `earlier` を引いた値 (下は 0) @test(allocations_are_charged_to_the_open_frames)
    #[must_use]
    pub const fn since(self, earlier: Allocated) -> Allocated {
        Allocated { count: self.count.saturating_sub(earlier.count), bytes: self.bytes.saturating_sub(earlier.bytes) }
    }

    /// 欄ごとの和 (上は飽和)。
    ///
    /// # 契約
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
    capture: Capture,
    events: Vec<(u64, u64, Event)>,
    max_events: usize,
    dropped: u64,
    blocks: Blocks,
    missing: BTreeMap<(String, String), bool>,
    stats: BTreeMap<&'static str, u64>,
}

/// 先頭の番地ごとの、ブロックの呼び出しの数え。段ごとに分けて持つ (番地と段の組を鍵にすると、鍵が 16 バイトになる)。
#[derive(Debug, Default)]
struct Blocks {
    baseline: BTreeMap<u64, BlockStat>,
    optimized: BTreeMap<u64, BlockStat>,
}

impl Blocks {
    /// # 契約
    /// - 後: 段 `tier` の数え @test(block_runs_are_summed_per_entry_and_tier)
    /// - 変える: self
    ///
    /// 篩型で絞らない: 番地はどの値でも (引く鍵にするだけ)
    #[flux_rs::spec(fn(&mut Self, Tier) -> &mut BTreeMap<u64, BlockStat>)]
    const fn of(&mut self, tier: Tier) -> &mut BTreeMap<u64, BlockStat> {
        match tier {
            Tier::Baseline => &mut self.baseline,
            Tier::Optimized => &mut self.optimized,
        }
    }

    /// # 契約
    /// - 後: 全ての段の、段・先頭の番地・数え @test(block_runs_are_summed_per_entry_and_tier)
    ///
    /// 篩型で絞らない: 番地と数えはどの値でも (並べるだけ)
    #[flux_rs::spec(fn(&Self) -> impl Iterator<Item = (Tier, u64, &BlockStat)>)]
    fn rows(&self) -> impl Iterator<Item = (Tier, u64, &BlockStat)> {
        let baseline = self.baseline.iter().map(|(entry, stat)| (Tier::Baseline, *entry, stat));
        baseline.chain(self.optimized.iter().map(|(entry, stat)| (Tier::Optimized, *entry, stat)))
    }
}

/// 時計を読む時間を見積もるために読む回数。
const CALIBRATION_READS: u64 = 64;

impl<C: Clock, A: Allocs> Recorder<C, A> {
    /// 時計 `clock` と確保の数え `allocs` で記録を始める。`sampling` はゲストの呼び出しの連なりの
    /// 標本を取る命令の間隔 (取らないなら `None`)。
    ///
    /// # 契約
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
        Recorder {
            clock,
            allocs,
            nodes: vec![Node::new(None, ROOT)],
            stack: Vec::new(),
            sampling,
            unbalanced: 0,
            reads: 0,
            read_cost_ns,
            start_ns,
            start,
            names: Names::default(),
            capture: Capture::none(),
            events: Vec::new(),
            max_events: MAX_EVENTS,
            dropped: 0,
            blocks: Blocks::default(),
            missing: BTreeMap::new(),
            stats: BTreeMap::new(),
        }
    }

    /// 覚える出来事の上限を `max_events` にした記録器 (既定は [`MAX_EVENTS`])。
    ///
    /// # 契約
    /// - 後: 出来事を `max_events` 個まで覚え、超えた分は捨てて数える記録器 @test(every_event_is_kept_or_counted)
    ///
    /// 篩型で絞らない: 上限は任意の値 (0 なら全て捨てて数える)
    #[must_use]
    #[flux_rs::spec(fn(Self, usize) -> Recorder<C, A>)]
    pub const fn with_max_events(mut self, max_events: usize) -> Self {
        self.max_events = max_events;
        self
    }

    /// API の呼び出しの引数と戻り値を `capture` の対象について記録する記録器。
    ///
    /// # 契約
    /// - 後: 記録する API の対象を `capture` にした記録器 @test(argument_capture_follows_patterns_and_limits)
    #[must_use]
    pub fn with_capture(mut self, capture: Capture) -> Recorder<C, A> {
        self.capture = capture;
        self
    }

    /// 今いる節 (開いている一番内側の枠、無ければ根)。
    ///
    /// # 契約
    /// - 後: 開いている一番内側の枠の節、無ければ根
    fn current(&self) -> NodeId {
        self.stack.last().map_or(ROOT, |opened| opened.node)
    }

    /// 時計を読む (読んだ回数に数える)。
    ///
    /// # 契約
    /// - 後: 時計の今の時刻。読んだ回数を一つ増やす
    /// - 変える: self.clock, self.reads
    ///
    /// 篩型で絞らない: 時計の読みは任意の値
    #[flux_rs::spec(fn(&mut Self) -> u64)]
    fn now(&mut self) -> u64 {
        self.reads = self.reads.saturating_add(1);
        self.clock.now_ns()
    }

    /// 節 `parent` の子の枠 `frame` の節 (無ければ作る)。
    ///
    /// # 契約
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
    /// - 後: 開いている枠の数 @test(an_unclosed_frame_is_closed_by_its_parent_and_counted)
    ///
    /// 篩型で絞らない: 開いている枠の数は入れ子に応じた任意の値
    #[must_use]
    #[flux_rs::spec(fn(&Self) -> usize)]
    pub const fn depth(&self) -> usize {
        self.stack.len()
    }

    /// 記録を終え、開いている枠を全て閉じて (閉じ忘れに数える)、自分だけの分の行にする。
    ///
    /// # 契約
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
        let meta = Meta { unbalanced: self.unbalanced, clock_reads: self.reads, read_cost_ns: self.read_cost_ns, sampling: self.sampling, dropped: self.dropped };
        let mut blocks: Vec<BlockRow> = self.blocks.rows().map(|(tier, entry, stat)| BlockRow { entry, tier, calls: stat.calls, steps: stat.steps, exits: stat.exits, place: self.names.place(entry) }).collect();
        blocks.sort_by(|a, b| b.steps.cmp(&a.steps).then(a.entry.cmp(&b.entry)).then(a.tier.cmp(&b.tier)));
        let stats = self.stats.iter().map(|(key, value)| ((*key).to_owned(), *value)).collect();
        let missing = self.missing.iter().map(|((module, symbol), called)| Missing { module: module.clone(), symbol: symbol.clone(), called: *called }).collect();
        let timeline = self.events.iter().map(|(wall_ns, at_ns, event)| Timed { wall_ns: *wall_ns, at_ns: *at_ns, mark: self.mark(event) }).collect();
        Profile { meta, rows, blocks, stats, missing, timeline }
    }

    /// 出来事を、名前を引いた形にする。
    ///
    /// # 契約
    /// - 後: 出来事の値はそのままに、API は `モジュール!名前`、呼び出し元と停止の呼び出しの連なりは名前にした形
    fn mark(&self, event: &Event) -> Mark {
        match event {
            Event::Frame { window, width, height } => Mark::Frame { window: *window, width: *width, height: *height },
            Event::Input(kind) => Mark::Input(*kind),
            Event::SoundOpen { stream, rate, bytes_per_second } => Mark::SoundOpen { stream: *stream, rate: *rate, bytes_per_second: *bytes_per_second },
            Event::Sound { stream, bytes } => Mark::Sound { stream: *stream, bytes: *bytes },
            Event::SoundStarved { stream } => Mark::SoundStarved { stream: *stream },
            Event::Gauges(gauges) => Mark::Gauges(*gauges),
            Event::Call { module, name, caller, args, returned } => Mark::Call { api: format!("{module}!{name}"), caller: self.names.place((*caller).into()), args: args.clone(), returned: *returned },
            Event::Stop { eip, reason, stack } => Mark::Stop { eip: *eip, reason: reason.clone(), stack: stack.iter().map(|frame| self.names.label(*frame)).collect() },
        }
    }

    /// 根から節 `id` までの枠の名前。
    ///
    /// # 契約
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

    /// 篩型で絞らない: 命令の数は任意の値 (飽和して足す)
    #[flux_rs::spec(fn(&mut Self, u64))]
    fn steps(&mut self, steps: u64) {
        let at = self.current();
        if let Some(node) = self.nodes.get_mut(at.0) {
            node.steps = node.steps.saturating_add(steps);
        }
    }

    fn sampling(&self) -> Option<NonZeroU64> {
        self.sampling
    }

    /// 篩型で絞らない: 基底と大きさは任意の値 (名前の表に覚えるだけ)
    #[flux_rs::spec(fn(&mut Self, &str, u32, u32))]
    fn module(&mut self, name: &str, base: u32, size: u32) {
        self.names.module(name, base, size);
    }

    /// 篩型で絞らない: アドレスは任意の値 (名前の表に覚えるだけ)
    #[flux_rs::spec(fn(&mut Self, u32, &str))]
    fn symbol(&mut self, addr: u32, name: &str) {
        self.names.symbol(addr, name);
    }

    /// 篩型で絞らない: 時刻は任意の値 (上限までは順に覚え、超えた分は数える)
    #[flux_rs::spec(fn(&mut Self, u64, Event))]
    fn event(&mut self, at_ns: u64, event: Event) {
        if self.events.len() >= self.max_events {
            self.dropped = self.dropped.saturating_add(1);
            return;
        }
        let wall_ns = self.now().saturating_sub(self.start_ns);
        self.events.push((wall_ns, at_ns, event));
    }

    fn block(&mut self, run: BlockRun) {
        let stat = self.blocks.of(run.tier).entry(run.entry).or_default();
        stat.calls = stat.calls.saturating_add(1);
        stat.steps = stat.steps.saturating_add(run.steps);
        if let Some(count) = stat.exits.get_mut(run.exit.index()) {
            *count = count.saturating_add(1);
        }
    }

    fn wants_args(&mut self, module: &str, name: &str) -> bool {
        self.capture.take(module, name)
    }

    fn missing(&mut self, module: &str, symbol: &str, called: bool) {
        let seen = self.missing.entry((module.to_owned(), symbol.to_owned())).or_insert(false);
        *seen = *seen || called;
    }

    /// 篩型で絞らない: 数は任意の値 (名前の表に置くだけ)
    #[flux_rs::spec(fn(&mut Self, &str, u64))]
    fn stat(&mut self, key: &'static str, value: u64) {
        self.stats.insert(key, value);
    }
}
