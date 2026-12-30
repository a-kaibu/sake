//! 命令の語の相手を書く。
use super::*;

impl Writer<'_> {
    /// 引数 `cells` を書く。`lanes` は (書き先の成分, 引数の番号)。
    ///
    /// # 契約
    /// - 後: 引数 `cells` を書く。`lanes` は (書き先の成分, 引数の番号) @test(sake::guests d3dcompile::the_default_host_matches_windows)
    #[flux_rs::spec(fn(&mut Self, &[Cell], &[(u8, u8)], Shape, Option<crate::lower::code::ArrayAt>) -> ())]
    pub(super) fn source(&mut self, cells: &[Cell], lanes: &[(u8, u8)], shape: Shape, array: Option<crate::lower::code::ArrayAt>) {
        let Some(&first) = cells.first() else { return };
        if first.as_word().is_some() {
            if shape == Shape::Single {
                let value = self.literal(Cell::at(cells, lanes.first().map(|own| usize::from(own.1)).absent(Absent::Empty, 0)));
                self.words.extend([0x4001, value]);
            } else {
                self.words.push(0x4002);
                for to in 0..4 {
                    let word = lanes.iter().find(|own| own.0 == to).map(|own| self.literal(Cell::at(cells, usize::from(own.1))));
                    self.words.push(word.absent(Absent::NotFound, 0));
                }
            }
            return;
        }
        let mapped: Vec<(u8, u8)> =
            lanes.iter().filter_map(|&(to, from)| Some((to, self.lane(cells.get(usize::from(from)).copied()?)))).collect();
        let picks = match shape {
            Shape::Single => 0xa | (u32::from(mapped.first().map(|own| own.1).absent(Absent::Empty, 0)) << 4),
            Shape::Four => 0x6 | (swizzle(spread(&mapped)) << 4),
        };
        let modifier = u32::from(first.negative) | (u32::from(first.absolute) << 1);
        let (own, all): (u32, Vec<Index>) = match (first.base, array) {
            (Base::Table(slot, _, _), Some((number, _, index))) => {
                (kind::ARRAY, vec![(short(number), None), (slot, self.moved(index))])
            }
            (Base::Table(slot, _, index), None) => (kind::TABLE, vec![(slot, self.moved(index))]),
            (Base::Lane(value, lane), _) => (kind::TEMP, vec![(self.seat((value, lane)).0, None)]),
            (Base::Input(register, _), _) => (kind::INPUT, vec![(register, None)]),
            (Base::Constant(block, slot, _, index), _) => {
                let block = self.blocks.get(&block).copied();
                (kind::CONSTANT, vec![(self.kept(block, 0), None), (slot, self.moved(index))])
            }
            (Base::Special(own), _) => (own, Vec::new()),
            (Base::Word(_) | Base::Thing(..) | Base::Unset(_), _) => (kind::NULL, Vec::new()),
            (Base::Lost, _) => (self.kept(None, kind::NULL), Vec::new()),
        };
        self.operand(picks | (own << 12), modifier, &all);
    }

    /// 書き先の引数。答えは (書き先の成分, 命令の成分)。
    ///
    /// # 契約
    /// - 後: 書き先の引数。答えは (書き先の成分, 命令の成分) @test(sake::guests d3dcompile::the_default_host_matches_windows)
    #[flux_rs::spec(fn(&mut Self, Option<&Out>) -> Vec<(u8, u8)>)]
    pub(super) fn target(&mut self, out: Option<&Out>) -> Vec<(u8, u8)> {
        let Some(out) = out else {
            self.words.push(kind::NULL << 12);
            return Vec::new();
        };
        let (own, all, lanes): (u32, Vec<Index>, Vec<(u8, u8)>) = match &out.target {
            Target::Value(value) => {
                let register = out.lanes.first().map(|&(lane, _)| self.seat((*value, lane)).0).absent(Absent::Empty, 0);
                let lanes = out.lanes.iter().map(|&(lane, from)| (self.seat((*value, lane)).1, from)).collect();
                (kind::TEMP, vec![(register, None)], lanes)
            }
            Target::Output(register) => (kind::OUTPUT, vec![(*register, None)], out.lanes.clone()),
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
    #[flux_rs::spec(fn(&mut Self, u32, _) -> ())]
    pub(super) fn instruction(&mut self, op: u32, body: impl FnOnce(&mut Self)) {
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
    #[flux_rs::spec(fn(&mut Self, Op) -> ())]
    pub(super) fn bare(&mut self, op: Op) {
        self.instruction(u32::from(op.0), |_| {});
    }

    /// 条件を1つ読む命令。
    ///
    /// # 契約
    /// - 後: 条件を1つ読む命令 @test(sake::guests d3dcompile::the_default_host_matches_windows)
    #[flux_rs::spec(fn(&mut Self, Op, Cell, bool) -> ())]
    pub(super) fn testing(&mut self, op: Op, cell: Cell, nonzero: bool) {
        let head = u32::from(op.0) | if nonzero { 1 << 18 } else { 0 };
        self.instruction(head, |own| own.source(&[cell], &[(0, 0)], Shape::Single, None));
    }

    /// 書かれたとおりに計算する命令の、頭の語に付ける成分の印。
    ///
    /// # 契約
    /// - 後: 書かれたとおりに計算する命令の、頭の語に付ける成分の印 @test(sake::guests d3dcompile::the_default_host_matches_windows)
    #[flux_rs::spec(fn(&mut Self, &Inst) -> u32)]
    pub(super) fn exactness(&mut self, own: &Inst) -> u32 {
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
    #[flux_rs::spec(fn(&mut Self, &Inst) -> ())]
    pub(super) fn inst(&mut self, own: &Inst) {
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
                // 読む引数は一つの並べ替えで両方の書き先に使う。合わない組み合わせは実機で確かめていないので翻訳を拒む。
                let both = shared(&one, &two);
                writer.kept(both, one)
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
                    let from = lanes.first().map(|own| own.1).absent(Absent::Empty, 0);
                    writer.source(source, &[(0, from), (1, from), (2, from), (3, from)], Shape::Four, None);
                } else {
                    writer.source(source, &lanes, if single || (at == 1 && !writer.modern && own.op.shifts()) { Shape::Single } else { Shape::Four }, own.array);
                }
            }
        });
    }
}
