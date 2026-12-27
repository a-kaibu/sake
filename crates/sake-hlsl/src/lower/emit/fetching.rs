//! 資源を読む命令と手順の書き出し。
use super::*;

impl Writer<'_> {
    /// 物を読む命令。
    ///
    /// # 契約
    /// - 後: 物を読む命令 @test(sake::guests d3dcompile::the_default_host_matches_windows)
    #[flux_rs::spec(fn(&mut Self, &Inst, &Fetch) -> ())]
    pub(super) fn fetching(&mut self, own: &Inst, fetch: &Fetch) {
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
            let part = |at: usize| u32::from(fetch.offset.get(at).copied().absent(Absent::PastEnd, 0).cast_unsigned() & 15);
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
    #[flux_rs::spec(fn(&mut Self, Op, Option<Bound>, &[(u8, u8)]) -> ())]
    pub(super) fn resource(&mut self, op: Op, bound: Option<Bound>, lanes: &[(u8, u8)]) {
        let picks = if matches!(op, Op::SAMPLE_C | Op::SAMPLE_C_LZ) {
            [0; 4]
        } else {
            let mut left: Vec<u8> = (0..4).filter(|lane| !lanes.iter().any(|own| own.1 == *lane)).collect();
            let mut own = [0; 4];
            for (to, slot) in own.iter_mut().enumerate() {
                let found = lanes.iter().find(|own| usize::from(own.0) == to).map(|own| own.1);
                *slot = found.absent_with(Absent::Omitted, || if left.is_empty() { 0 } else { left.remove(0) });
            }
            own
        };
        self.operand(0x6 | (swizzle(picks) << 4) | (kind::RESOURCE << 12), 0, &[(bound.map(|own| own.slot).absent(Absent::Omitted, 0), None)]);
    }

    /// 並び。
    ///
    /// # 契約
    /// - 後: 並びの順の命令の語が、今の語の後ろに続く @test(sake::guests d3dcompile::the_default_host_matches_windows)
    #[flux_rs::spec(fn(&mut Self, &[Step]) -> ())]
    pub(in crate::lower) fn steps(&mut self, all: &[Step]) {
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
    #[flux_rs::spec(fn(&mut Self, &Copies) -> ())]
    pub(super) fn transcribed(&mut self, copies: &Copies) {
        // 割り当ての無い成分は、写しを書く所で失ったと印が付く。
        let seats = self.seats;
        let seat = |cell: Cell| cell.lane().and_then(|lane| seats.get(&lane)).copied();
        let mut left: Vec<((u32, u8), Cell)> = copies
            .iter()
            .map(|&(to, cell)| (self.seat(to), cell))
            .filter(|&(to, cell)| !(cell.bare() && seat(cell) == Some(to)))
            .collect();
        let mut moved: Vec<((u32, u8), (u32, u8))> = Vec::new();
        while !left.is_empty() {
            let used = |to: (u32, u8), skip: usize| {
                left.iter().enumerate().any(|(at, (_, cell))| {
                    at != skip && (seat(*cell) == Some(to) && !moved.iter().any(|one| one.0 == to) || cell.index().and_then(|lane| seats.get(&lane)) == Some(&to))
                })
            };
            let ready: Vec<usize> = (0..left.len()).filter(|&at| left.get(at).is_some_and(|(to, _)| !used(*to, at))).collect();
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
            let from = |cell: Cell| {
                let place = seat(cell)?;
                Some(moved.iter().find(|one| one.0 == place).map(|one| one.1).absent(Absent::NotFound, place))
            };
            let group: Vec<usize> = ready
                .into_iter()
                .filter(|&at| {
                    left.get(at).is_some_and(|&(other, own)| {
                        other.0 == to.0
                            && own.negative == cell.negative
                            && own.absolute == cell.absolute
                            && match (from(cell), from(own)) {
                                (Some(left), Some(right)) => left.0 == right.0,
                                (None, None) => cell.mates(own),
                                (_, _) => false,
                            }
                    })
                })
                .collect();
            let parts: Vec<((u32, u8), Cell)> = group.iter().filter_map(|&at| left.get(at)).copied().collect();
            let place = from(cell);
            let lanes: Vec<(u8, u8)> = parts.iter().enumerate().map(|(at, (to, _))| (to.1, small(at))).collect();
            let picks: Vec<(u8, u8)> = parts.iter().filter_map(|&(to, own)| Some((to.1, from(own)?.1))).collect();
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
