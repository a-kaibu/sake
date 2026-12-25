//! 命令を、シェーダーの区画の語の並びにする。

use std::collections::BTreeMap;

use crate::numbers::{short, small};
use crate::lower::allocate::Seats;
use crate::lower::code::{Base, Cell, Copies, Fetch, Inst, Op, Out, Step, Target};

/// 物の、割り当てた番号と次元と答えの型。
#[derive(Clone, Copy, Debug)]
pub(super) struct Bound {
    /// 割り当てた番号。
    pub(super) slot: u32,
    /// 次元の番号。
    pub(super) dimension: u32,
    /// 成分ごとの答えの型 (4 ビットずつ)。
    pub(super) returns: u32,
}

/// 語を並べている途中。
pub(super) struct Writer<'a> {
    /// 語。
    pub(super) words: Vec<u32>,
    /// 割り当て。
    pub(super) seats: &'a Seats,
    /// 写しの入れ替えに使うレジスタ。
    pub(super) spare: u32,
    /// `spare` を使った。
    pub(super) spared: bool,
    /// `cbuffer` の番号ごとの、割り当てた番号。
    pub(super) blocks: BTreeMap<usize, u32>,
    /// 物の変数と並びの中の番号から、割り当て。
    pub(super) things: BTreeMap<(usize, u32), Bound>,
    /// 5 以上か。
    pub(super) modern: bool,
    /// 並びに書いた命令の数。
    pub(super) count: u32,
}

/// 引数の読み方。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Shape {
    /// 1つの成分。
    Single,
    /// 4 個の成分。
    Four,
}

/// 引数の種類の番号。
mod kind {
    pub(super) const TEMP: u32 = 0;
    pub(super) const INPUT: u32 = 1;
    pub(super) const OUTPUT: u32 = 2;
    pub(super) const ARRAY: u32 = 3;
    pub(super) const SAMPLER: u32 = 6;
    pub(super) const RESOURCE: u32 = 7;
    pub(super) const CONSTANT: u32 = 8;
    pub(super) const TABLE: u32 = 9;
    pub(super) const NULL: u32 = 13;
    pub(super) const RASTERIZER: u32 = 14;
}

/// 4 個の成分の読み方の語の部分。
///
/// # 契約
/// - 後: 4 個の成分の読み方の語の部分 @test(sake::guests d3dcompile::the_default_host_matches_windows)
///
/// 篩型で絞らない: 型の確かめを通ったどの式でも
#[flux_rs::spec(fn([u8; 4]) -> u32)]
fn swizzle(lanes: [u8; 4]) -> u32 {
    lanes.iter().rev().fold(0, |sum, &lane| (sum << 2) | u32::from(lane & 3))
}

/// `at` から書かれた成分だけの、`lanes` の順の成分の並び。空きは最初の成分で埋める。
///
/// # 契約
/// - 後: `at` から書かれた成分だけの、`lanes` の順の成分の並び。空きは最初の成分で埋める @test(sake::guests d3dcompile::the_default_host_matches_windows)
///
/// 篩型で絞らない: 型の確かめを通ったどの式でも
#[flux_rs::spec(fn(&[(u8, u8)]) -> [u8; 4])]
fn spread(lanes: &[(u8, u8)]) -> [u8; 4] {
    let first = lanes.iter().min_by_key(|own| own.0).map_or(0, |own| own.1);
    [0, 1, 2, 3].map(|to| lanes.iter().find(|own| own.0 == to).map_or(first, |own| own.1))
}

/// 番号の語。
type Index = (u32, Option<(u32, u8)>);

impl Writer<'_> {
    /// 番号 1 つか 2 つの引数の頭の語に付ける、番号の形。
    ///
    /// # 契約
    /// - 後: 番号 1 つか 2 つの引数の頭の語に付ける、番号の形 @test(sake::guests d3dcompile::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 型の確かめを通ったどの式でも
    #[flux_rs::spec(fn(&[Index]) -> u32)]
    fn ranked(all: &[Index]) -> u32 {
        let rank = short(all.len());
        all.iter().enumerate().fold(rank << 20, |sum, (at, (number, moved))| {
            let form = match (moved, number) {
                (None, _) => 0,
                (Some(_), 0) => 2,
                (Some(_), _) => 3,
            };
            sum | (form << (short(at).saturating_mul(3).saturating_add(22)))
        })
    }

    /// 引数の語。
    ///
    /// # 契約
    /// - 後: 引数の語 @test(sake::guests d3dcompile::the_default_host_matches_windows)
    /// - 変える: self
    ///
    /// 篩型で絞らない: 型の確かめを通ったどの式でも
    #[flux_rs::spec(fn(&mut Self, u32, u32, &[Index]) -> ())]
    fn operand(&mut self, head: u32, modifier: u32, all: &[Index]) {
        let own = head | Self::ranked(all);
        if modifier == 0 {
            self.words.push(own);
        } else {
            self.words.push(own | 0x8000_0000);
            self.words.push(1 | (modifier << 6));
        }
        for &(number, moved) in all {
            match moved {
                None => self.words.push(number),
                Some((register, lane)) => {
                    if number != 0 {
                        self.words.push(number);
                    }
                    self.words.push(0x0010_000a | (u32::from(lane) << 4));
                    self.words.push(register);
                }
            }
        }
    }

    /// 値の成分の割り当て。
    ///
    /// # 契約
    /// - 後: 値の成分の割り当て @test(sake::guests d3dcompile::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 型の確かめを通ったどの式でも
    #[flux_rs::spec(fn(&Self, (usize, u8)) -> (u32, u8))]
    fn seat(&self, lane: (usize, u8)) -> (u32, u8) {
        self.seats.get(&lane).copied().unwrap_or((0, 0))
    }

    /// 成分 `cell` の、レジスタの中の成分。
    ///
    /// # 契約
    /// - 後: 成分 `cell` の、レジスタの中の成分 @test(sake::guests d3dcompile::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 型の確かめを通ったどの式でも
    #[flux_rs::spec(fn(&Self, Cell) -> u8)]
    fn lane(&self, cell: Cell) -> u8 {
        match cell.base {
            Base::Lane(value, lane) => self.seat((value, lane)).1,
            Base::Input(_, lane) | Base::Constant(_, _, lane, _) | Base::Table(_, lane, _) => lane,
            Base::Word(_) | Base::Special(_) | Base::Thing(..) | Base::Unset(_) => 0,
        }
    }

    /// 引数 `cells` を書く。`lanes` は (書き先の成分, 引数の番号)。
    ///
    /// # 契約
    /// - 後: 引数 `cells` を書く。`lanes` は (書き先の成分, 引数の番号) @test(sake::guests d3dcompile::the_default_host_matches_windows)
    /// - 変える: self
    ///
    /// 篩型で絞らない: 型の確かめを通ったどの式でも
    #[flux_rs::spec(fn(&mut Self, &[Cell], &[(u8, u8)], Shape, Option<crate::lower::code::ArrayAt>) -> ())]
    fn source(&mut self, cells: &[Cell], lanes: &[(u8, u8)], shape: Shape, array: Option<crate::lower::code::ArrayAt>) {
        let Some(&first) = cells.first() else { return };
        if first.as_word().is_some() {
            let word = |at: u8| cells.get(usize::from(at)).and_then(|cell| cell.as_word()).unwrap_or(0);
            if shape == Shape::Single {
                let value = word(lanes.first().map_or(0, |own| own.1));
                self.words.extend([0x4001, value]);
            } else {
                self.words.push(0x4002);
                self.words.extend([0, 1, 2, 3].map(|to| lanes.iter().find(|own| own.0 == to).map_or(0, |own| word(own.1))));
            }
            return;
        }
        let mapped: Vec<(u8, u8)> =
            lanes.iter().filter_map(|&(to, from)| Some((to, self.lane(cells.get(usize::from(from)).copied()?)))).collect();
        let picks = match shape {
            Shape::Single => 0xa | (u32::from(mapped.first().map_or(0, |own| own.1)) << 4),
            Shape::Four => 0x6 | (swizzle(spread(&mapped)) << 4),
        };
        let modifier = u32::from(first.negative) | (u32::from(first.absolute) << 1);
        let moved = |index: Option<(usize, u8)>| index.map(|lane| self.seat(lane));
        let (own, all): (u32, Vec<Index>) = match (first.base, array) {
            (Base::Table(slot, _, _), Some((number, _, index))) => {
                (kind::ARRAY, vec![(short(number), None), (slot, moved(index))])
            }
            (Base::Table(slot, _, index), None) => (kind::TABLE, vec![(slot, moved(index))]),
            (Base::Lane(value, lane), _) => (kind::TEMP, vec![(self.seat((value, lane)).0, None)]),
            (Base::Input(register, _), _) => (kind::INPUT, vec![(u32::from(register), None)]),
            (Base::Constant(block, slot, _, index), _) => (kind::CONSTANT, vec![(self.blocks.get(&block).copied().unwrap_or(0), None), (slot, moved(index))]),
            (Base::Special(own), _) => (own, Vec::new()),
            (Base::Word(_) | Base::Thing(..) | Base::Unset(_), _) => (kind::NULL, Vec::new()),
        };
        self.operand(picks | (own << 12), modifier, &all);
    }

    /// 書き先の引数。答えは (書き先の成分, 命令の成分)。
    ///
    /// # 契約
    /// - 後: 書き先の引数。答えは (書き先の成分, 命令の成分) @test(sake::guests d3dcompile::the_default_host_matches_windows)
    /// - 変える: self
    ///
    /// 篩型で絞らない: 型の確かめを通ったどの式でも
    #[flux_rs::spec(fn(&mut Self, Option<&Out>) -> Vec<(u8, u8)>)]
    fn target(&mut self, out: Option<&Out>) -> Vec<(u8, u8)> {
        let Some(out) = out else {
            self.words.push(kind::NULL << 12);
            return Vec::new();
        };
        let (own, all, lanes): (u32, Vec<Index>, Vec<(u8, u8)>) = match &out.target {
            Target::Value(value) => {
                let register = out.lanes.first().map_or(0, |&(lane, _)| self.seat((*value, lane)).0);
                let lanes = out.lanes.iter().map(|&(lane, from)| (self.seat((*value, lane)).1, from)).collect();
                (kind::TEMP, vec![(register, None)], lanes)
            }
            Target::Output(register) => (kind::OUTPUT, vec![(u32::from(*register), None)], out.lanes.clone()),
            Target::Special(own) => {
                self.words.push((own << 12) | 1);
                return out.lanes.iter().take(1).copied().collect();
            }
            Target::Array(number, slot, index) => {
                let moved = index.map(|lane| self.seat(lane));
                (kind::ARRAY, vec![(short(*number), None), (*slot, moved)], out.lanes.clone())
            }
        };
        let mask = lanes.iter().fold(0_u32, |sum, &(lane, _)| sum | (1 << (lane & 3)));
        self.operand(0x2 | (mask << 4) | (own << 12), 0, &all);
        lanes
    }

    /// 頭の語を `op` として、`body` の書く命令1つ。
    ///
    /// # 契約
    /// - 後: 頭の語を `op` として、`body` の書く命令1つ @test(sake::guests d3dcompile::the_default_host_matches_windows)
    /// - 変える: self
    ///
    /// 篩型で絞らない: 型の確かめを通ったどの式でも
    #[flux_rs::spec(fn(&mut Self, u32, _) -> ())]
    fn instruction(&mut self, op: u32, body: impl FnOnce(&mut Self)) {
        let at = self.words.len();
        self.words.push(op);
        body(self);
        let length = short(self.words.len().saturating_sub(at));
        if let Some(head) = self.words.get_mut(at) {
            *head |= length << 24;
        }
        self.count = self.count.saturating_add(1);
    }

    /// 引数の無い命令。
    ///
    /// # 契約
    /// - 後: 引数の無い命令 @test(sake::guests d3dcompile::the_default_host_matches_windows)
    /// - 変える: self
    ///
    /// 篩型で絞らない: 型の確かめを通ったどの式でも
    #[flux_rs::spec(fn(&mut Self, Op) -> ())]
    fn bare(&mut self, op: Op) {
        self.instruction(u32::from(op.0), |_| {});
    }

    /// 条件を1つ読む命令。
    ///
    /// # 契約
    /// - 後: 条件を1つ読む命令 @test(sake::guests d3dcompile::the_default_host_matches_windows)
    /// - 変える: self
    ///
    /// 篩型で絞らない: 型の確かめを通ったどの式でも
    #[flux_rs::spec(fn(&mut Self, Op, Cell, bool) -> ())]
    fn testing(&mut self, op: Op, cell: Cell, nonzero: bool) {
        let head = u32::from(op.0) | if nonzero { 1 << 18 } else { 0 };
        self.instruction(head, |own| own.source(&[cell], &[(0, 0)], Shape::Single, None));
    }

    /// 書かれたとおりに計算する命令の、頭の語に付ける成分の印。
    ///
    /// # 契約
    /// - 後: 書かれたとおりに計算する命令の、頭の語に付ける成分の印 @test(sake::guests d3dcompile::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 型の確かめを通ったどの式でも
    #[flux_rs::spec(fn(&Self, &Inst) -> u32)]
    fn exactness(&self, own: &Inst) -> u32 {
        if !own.precise || !self.modern {
            return 0;
        }
        let mut head = 0;
        for out in own.outs.iter().flatten() {
            for (lane, _) in &out.lanes {
                let lane = if let Target::Value(value) = out.target { self.seat((value, *lane)).1 } else { *lane };
                head |= (1_u32 << 19).wrapping_shl(u32::from(lane));
            }
        }
        head
    }

    /// 命令1つ。
    ///
    /// # 契約
    /// - 後: 命令1つ @test(sake::guests d3dcompile::the_default_host_matches_windows)
    /// - 変える: self
    ///
    /// 篩型で絞らない: 型の確かめを通ったどの式でも
    #[flux_rs::spec(fn(&mut Self, &Inst) -> ())]
    fn inst(&mut self, own: &Inst) {
        if let Some(fetch) = &own.fetch {
            self.fetching(own, fetch);
            return;
        }
        let head = u32::from(own.op.0) | if own.saturate { 1 << 13 } else { 0 };
        let head = head | self.exactness(own);
        let double = matches!(own.op, Op::SINCOS | Op::UDIV | Op::IMUL | Op::UMUL);
        self.instruction(head, |writer| {
            let [first, second] = &own.outs;
            let lanes = if double {
                let (first, second) = if matches!(own.op, Op::IMUL | Op::UMUL) { (second, first) } else { (first, second) };
                let one = writer.target(first.as_ref());
                let two = writer.target(second.as_ref());
                if one.is_empty() { two } else { one }
            } else {
                writer.target(first.as_ref())
            };
            let single = lanes.iter().all(|own| Some(own.0) == lanes.first().map(|first| first.0));
            for (at, source) in own.sources.iter().enumerate() {
                let literal = source.first().is_some_and(|cell| cell.as_word().is_some());
                if own.op.dots() {
                    let all: Vec<(u8, u8)> = crate::lower::build::whole(source.len());
                    writer.source(source, &all, Shape::Four, None);
                } else if matches!(own.op, Op::DIV | Op::NE) && at == 0 && single && literal {
                    let from = lanes.first().map_or(0, |own| own.1);
                    writer.source(source, &[(0, from), (1, from), (2, from), (3, from)], Shape::Four, None);
                } else {
                    writer.source(source, &lanes, if single || (at == 1 && !writer.modern && own.op.shifts()) { Shape::Single } else { Shape::Four }, own.array);
                }
            }
        });
    }

    /// 物を読む命令。
    ///
    /// # 契約
    /// - 後: 物を読む命令 @test(sake::guests d3dcompile::the_default_host_matches_windows)
    /// - 変える: self
    ///
    /// 篩型で絞らない: 型の確かめを通ったどの式でも
    #[flux_rs::spec(fn(&mut Self, &Inst, &Fetch) -> ())]
    fn fetching(&mut self, own: &Inst, fetch: &Fetch) {
        let bound = fetch.resource.and_then(|thing| self.things.get(&thing)).copied();
        let sampler = fetch.sampler.and_then(|thing| self.things.get(&thing)).copied();
        let mut head = u32::from(own.op.0) | self.exactness(own);
        match own.op {
            Op::RESINFO if fetch.whole => head |= 2 << 11,
            Op::SAMPLE_INFO if fetch.whole => head |= 1 << 11,
            _ => {}
        }
        let mut extended = Vec::new();
        if fetch.offset != [0; 3] {
            let part = |at: usize| u32::from(fetch.offset.get(at).copied().unwrap_or(0).cast_unsigned() & 15);
            extended.push(1 | (part(0) << 9) | (part(1) << 13) | (part(2) << 17));
        }
        let plain = matches!(own.op, Op::LOD | Op::SAMPLE_POS | Op::SAMPLE_INFO);
        if let Some(bound) = bound
            && self.modern
            && !plain
        {
            extended.push(2 | (bound.dimension << 6));
            extended.push(3 | (bound.returns << 6));
        }
        if !extended.is_empty() {
            head |= 0x8000_0000;
        }
        let last = extended.len().saturating_sub(1);
        self.instruction(head, |writer| {
            for (at, word) in extended.into_iter().enumerate() {
                writer.words.push(if at < last { word | 0x8000_0000 } else { word });
            }
            let lanes = writer.target(own.outs[0].as_ref());
            let mut sources = own.sources.iter();
            if own.op.evaluates() {
                let shapes = [Shape::Four, if own.op == Op::EVAL_SNAPPED { Shape::Four } else { Shape::Single }];
                for (at, (source, shape)) in sources.zip(shapes).enumerate() {
                    let all = if at == 0 { lanes.clone() } else { crate::lower::build::whole(source.len()) };
                    writer.source(source, &all, shape, None);
                }
                return;
            }
            if own.op != Op::SAMPLE_INFO && own.op != Op::BUFINFO && let Some(first) = sources.next()
                && own.op != Op::SAMPLE_POS {
                    let scalar = own.op == Op::RESINFO;
                    writer.source(first, &crate::lower::build::whole(first.len()), if scalar { Shape::Single } else { Shape::Four }, None);
                }
            if matches!(own.op, Op::GATHER_PO | Op::GATHER_PO_C) && let Some(offset) = sources.next() {
                writer.source(offset, &crate::lower::build::whole(offset.len()), Shape::Four, None);
            }
            match (own.op, bound) {
                (Op::SAMPLE_INFO, None) => writer.operand(0xa | (kind::RASTERIZER << 12), 0, &[]),
                (Op::SAMPLE_POS, None) => writer.operand(0x6 | (swizzle([0, 1, 0, 0]) << 4) | (kind::RASTERIZER << 12), 0, &[]),
                (_, _) => writer.resource(own.op, bound, &lanes),
            }
            if let Some(sampler) = sampler {
                let head = if own.op.gathers() && writer.modern { 0xa | (u32::from(fetch.channel) << 4) } else { 0 };
                writer.operand(head | (kind::SAMPLER << 12), 0, &[(sampler.slot, None)]);
            }
            if own.op == Op::SAMPLE_POS && let Some(first) = own.sources.first() {
                writer.source(first, &[(0, 0)], Shape::Single, None);
            }
            for source in sources {
                let shape = if own.op == Op::SAMPLE_D { Shape::Four } else { Shape::Single };
                writer.source(source, &crate::lower::build::whole(source.len()), shape, None);
            }
        });
    }

    /// 読む物の引数。書き先の成分 `lanes` に合わせて成分を選ぶ。
    ///
    /// # 契約
    /// - 後: 読む物の引数。書き先の成分 `lanes` に合わせて成分を選ぶ @test(sake::guests d3dcompile::the_default_host_matches_windows)
    /// - 変える: self
    ///
    /// 篩型で絞らない: 型の確かめを通ったどの式でも
    #[flux_rs::spec(fn(&mut Self, Op, Option<Bound>, &[(u8, u8)]) -> ())]
    fn resource(&mut self, op: Op, bound: Option<Bound>, lanes: &[(u8, u8)]) {
        let picks = if matches!(op, Op::SAMPLE_C | Op::SAMPLE_C_LZ) {
            [0; 4]
        } else {
            let mut left: Vec<u8> = (0..4).filter(|lane| !lanes.iter().any(|own| own.1 == *lane)).collect();
            let mut own = [0; 4];
            for (to, slot) in own.iter_mut().enumerate() {
                let found = lanes.iter().find(|own| usize::from(own.0) == to).map(|own| own.1);
                *slot = found.unwrap_or_else(|| if left.is_empty() { 0 } else { left.remove(0) });
            }
            own
        };
        self.operand(0x6 | (swizzle(picks) << 4) | (kind::RESOURCE << 12), 0, &[(bound.map_or(0, |own| own.slot), None)]);
    }

    /// 並び。
    ///
    /// # 契約
    /// - 後: 並びの順の命令の語が、今の語の後ろに続く @test(sake::guests d3dcompile::the_default_host_matches_windows)
    /// - 変える: self
    ///
    /// 篩型で絞らない: 型の確かめを通ったどの式でも
    #[flux_rs::spec(fn(&mut Self, &[Step]) -> ())]
    pub(super) fn steps(&mut self, all: &[Step]) {
        for step in all {
            match step {
                Step::Do(own) => self.inst(own),
                Step::Copy(copies) => self.transcribed(copies),
                Step::If { test, nonzero, then, other } => {
                    self.testing(Op::IF, *test, *nonzero);
                    self.steps(then);
                    if !other.is_empty() {
                        self.bare(Op::ELSE);
                        self.steps(other);
                    }
                    self.bare(Op::ENDIF);
                }
                Step::Loop(own) => {
                    self.bare(Op::LOOP);
                    self.steps(own);
                    self.bare(Op::ENDLOOP);
                }
                Step::Switch(test, cases) => {
                    self.instruction(u32::from(Op::SWITCH.0), |own| own.source(&[*test], &[(0, 0)], Shape::Single, None));
                    for (labels, own) in cases {
                        for label in labels {
                            match label {
                                Some(value) => self.instruction(u32::from(Op::CASE.0), |own| own.words.extend([0x4001, *value])),
                                None => self.bare(Op::DEFAULT),
                            }
                        }
                        self.steps(own);
                    }
                    self.bare(Op::ENDSWITCH);
                }
                Step::Break => self.bare(Op::BREAK),
                Step::BreakIf(test, nonzero) => self.testing(Op::BREAKC, *test, *nonzero),
                Step::Continue => self.bare(Op::CONTINUE),
                Step::Discard(test, nonzero) => self.testing(Op::DISCARD, *test, *nonzero),
                Step::Return => self.bare(Op::RET),
                Step::Hole(_) => {}
            }
        }
    }

    /// 同時の写しを、`mov` の並びにする。
    ///
    /// # 契約
    /// - 後: 同時の写しを、`mov` の並びにする @test(sake::guests d3dcompile::the_default_host_matches_windows)
    /// - 変える: self
    ///
    /// 篩型で絞らない: 型の確かめを通ったどの式でも
    #[flux_rs::spec(fn(&mut Self, &Copies) -> ())]
    fn transcribed(&mut self, copies: &Copies) {
        let seat = |own: &Self, cell: Cell| cell.lane().map(|lane| own.seat(lane));
        let mut left: Vec<((u32, u8), Cell)> = copies
            .iter()
            .map(|&(to, cell)| (self.seat(to), cell))
            .filter(|&(to, cell)| !(cell.bare() && seat(self, cell) == Some(to)))
            .collect();
        let mut moved: Vec<((u32, u8), (u32, u8))> = Vec::new();
        while !left.is_empty() {
            let used = |own: &Self, to: (u32, u8), skip: usize| {
                left.iter().enumerate().any(|(at, (_, cell))| {
                    at != skip && (seat(own, *cell) == Some(to) && !moved.iter().any(|one| one.0 == to) || cell.index().map(|lane| own.seat(lane)) == Some(to))
                })
            };
            let ready: Vec<usize> = (0..left.len()).filter(|&at| left.get(at).is_some_and(|(to, _)| !used(self, *to, at))).collect();
            let Some(&first) = ready.first() else {
                let Some(&(to, _)) = left.first() else { return };
                let lane = to.1;
                self.spared = true;
                self.instruction(u32::from(Op::MOV.0), |own| {
                    own.operand(0x2 | (1 << (lane & 3) << 4), 0, &[(own.spare, None)]);
                    own.operand(0xa | (u32::from(lane) << 4), 0, &[(to.0, None)]);
                });
                moved.push((to, (self.spare, lane)));
                continue;
            };
            let Some(&(to, cell)) = left.get(first) else { return };
            let from = |own: &Self, cell: Cell| {
                let place = seat(own, cell)?;
                Some(moved.iter().find(|one| one.0 == place).map_or(place, |one| one.1))
            };
            let group: Vec<usize> = ready
                .into_iter()
                .filter(|&at| {
                    left.get(at).is_some_and(|&(other, own)| {
                        other.0 == to.0
                            && own.negative == cell.negative
                            && own.absolute == cell.absolute
                            && match (from(self, cell), from(self, own)) {
                                (Some(left), Some(right)) => left.0 == right.0,
                                (None, None) => cell.mates(own),
                                (_, _) => false,
                            }
                    })
                })
                .collect();
            let parts: Vec<((u32, u8), Cell)> = group.iter().filter_map(|&at| left.get(at)).copied().collect();
            let place = from(self, cell);
            let lanes: Vec<(u8, u8)> = parts.iter().enumerate().map(|(at, (to, _))| (to.1, small(at))).collect();
            let picks: Vec<(u8, u8)> = parts.iter().filter_map(|&(to, own)| Some((to.1, from(self, own)?.1))).collect();
            let cells: Vec<Cell> = parts.iter().map(|own| own.1).collect();
            self.instruction(u32::from(Op::MOV.0), |own| {
                let mask = lanes.iter().fold(0_u32, |sum, &(lane, _)| sum | (1 << (lane & 3)));
                own.operand(0x2 | (mask << 4), 0, &[(to.0, None)]);
                let single = lanes.len() == 1;
                match place {
                    Some((register, _)) => {
                        let head = match picks.as_slice() {
                            [(_, lane)] => 0xa | (u32::from(*lane) << 4),
                            _ => 0x6 | (swizzle(spread(&picks)) << 4),
                        };
                        own.operand(head, u32::from(cell.negative) | (u32::from(cell.absolute) << 1), &[(register, None)]);
                    }
                    None => own.source(&cells, &lanes, if single { Shape::Single } else { Shape::Four }, None),
                }
            });
            let mut at = 0_usize;
            left.retain(|_| {
                let keep = !group.contains(&at);
                at = at.saturating_add(1);
                keep
            });
        }
    }
}
