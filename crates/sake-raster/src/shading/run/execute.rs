//! 命令を順に実行する。

use super::*;

impl<'a> Machine<'a> {
    /// 標本の命令 `sample`。
    ///
    /// # 契約
    /// - 後: 並べ替えた標本を書いた @test(sake::guests d3d11draw::the_default_host_matches_windows)
    pub(super) fn sample<S: Sampling>(&mut self, sample: &Sample, live: &Lane, from: &S) {
        let at = self.register(&sample.at);
        let found = match &sample.lod {
            Lod::Slopes => from.sample(sample.view, sample.sampler, &at, Level::Slopes),
            Lod::Given(level) => from.sample(sample.view, sample.sampler, &at, Level::Given(&self.read(level, 0))),
        };
        let made = sample.parts.map(|part| found.get(part).copied().absent(Absent::PastEnd, NONE));
        self.write(&sample.to, &made, live);
    }

    /// 入力から終わりまで進める。
    ///
    /// # 契約
    /// - 後: 出力・深さ・捨てていない並びは、全ての並びを別々に進めたものと同じ @test(a_shader_runs_every_lane) @test(sake::guests d3d11draw::the_default_host_matches_windows)
    pub(in crate::shading) fn run<S: Sampling>(&mut self, from: &S) {
        let mut live = self.active;
        self.kept = ALL;
        let mut frames: Vec<Frame> = Vec::new();
        let mut at = 0usize;
        let code = self.code;
        while let Some(step) = code.steps.get(at) {
            at = at.saturating_add(1);
            match step {
                Step::One(op, to, a) => self.parts(to, &live, |machine, part| unary(*op, &machine.read(a, part))),
                Step::Two(op, to, a, b) => self.parts(to, &live, |machine, part| {
                    let [a, b] = operands(*op, [a, b], |read| machine.read(read, part), |read| machine.integer(read, part));
                    binary(*op, &a, &b)
                }),
                Step::Mad(to, a, b, c) => self.parts(to, &live, |machine, part| {
                    let product = binary(Binary::Mul, &machine.read(a, part), &machine.read(b, part));
                    binary(Binary::Add, &product, &machine.read(c, part))
                }),
                Step::IntMad(to, a, b, c) => self.parts(to, &live, |machine, part| {
                    let product = pair(&machine.integer(a, part), &machine.integer(b, part), u32::wrapping_mul);
                    pair(&product, &machine.integer(c, part), u32::wrapping_add)
                }),
                Step::Product(signed, high, low, a, b) => self.both([high, low], &live, |machine, part| {
                    let (a, b) = (machine.integer(a, part), machine.integer(b, part));
                    let upper = if *signed { signed_high } else { unsigned_high };
                    [pair(&a, &b, upper), pair(&a, &b, u32::wrapping_mul)]
                }),
                Step::Quotient(quotient, rest, a, b) => self.both([quotient, rest], &live, |machine, part| {
                    let (a, b) = (machine.integer(a, part), machine.integer(b, part));
                    [pair(&a, &b, |a, b| a.checked_div(b).absent(Absent::DividedByZero, u32::MAX)), pair(&a, &b, |a, b| a.checked_rem(b).absent(Absent::DividedByZero, u32::MAX))]
                }),
                Step::Choose(to, test, a, b) => self.parts(to, &live, |machine, part| {
                    let mask = each(&machine.read(test, part), |word| truth(word != 0));
                    select(&mask, &machine.read(a, part), &machine.read(b, part))
                }),
                Step::Dot(width, to, a, b) => {
                    let sum = inner(*width, |part| (self.read(a, part), self.read(b, part)), binary);
                    self.write(to, &[sum; PARTS], &live);
                }
                Step::Sample(sample) => self.sample(sample, &live, from),
                Step::Store(slot, at, value) => {
                    let element = self.integer(at, 0);
                    let value = self.integer(value, 0);
                    if let Ok(slot) = u32::try_from(*slot) {
                        for ((live, element), value) in live.iter().zip(element).zip(value) {
                            if *live != 0 {
                                self.bank.store(slot, element.saturating_mul(4), value);
                            }
                        }
                    }
                }
                Step::Load(to, source, index, offset, parts) => self.pick(to, &self.load(source, index, offset), parts, &live),
                Step::Fetch(to, source, element, parts) => self.pick(to, &self.fetch(source, element), parts, &live),
                Step::Count(to, slot, taking) => self.count(to, *slot, *taking, &live),
                Step::Poke(source, count, index, offset, value) => self.poke(source, *count, (index, offset), value, &live),
                Step::Discard(wanted, test) => {
                    let gone = pair(&live, &self.passes(*wanted, test), |live, passed| live & passed);
                    self.kept = pair(&self.kept, &gone, |kept, gone| kept & !gone);
                }
                Step::If(wanted, test, other) => {
                    let passed = self.passes(*wanted, test);
                    let before = live;
                    live = pair(&before, &passed, |live, passed| live & passed);
                    frames.push(Frame::If(before, pair(&before, &passed, |live, passed| live & !passed)));
                    if live == NONE {
                        at = *other;
                    }
                }
                Step::Else(other) => {
                    if let Some(Frame::If(_, rest)) = frames.last() {
                        live = *rest;
                    }
                    if live == NONE {
                        at = *other;
                    }
                }
                Step::EndIf => {
                    if let Some(Frame::If(before, _)) = frames.pop() {
                        live = before;
                    }
                }
                Step::Loop => frames.push(Frame::Loop(live, 0)),
                Step::Leave(wanted, test) => {
                    let left = pair(&live, &self.passes(*wanted, test), |live, passed| live & passed);
                    let stay = |lane: &mut Lane| *lane = pair(lane, &left, |live, left| live & !left);
                    stay(&mut live);
                    // 繰り返しの中の条件の後でも、出た並びは続かない。
                    for frame in frames.iter_mut().rev() {
                        let Frame::If(before, rest) = frame else { break };
                        stay(before);
                        stay(rest);
                    }
                }
                Step::EndLoop(start) => {
                    if let Some(Frame::Loop(before, rounds)) = frames.last_mut() {
                        *rounds = rounds.saturating_add(1);
                        if live != NONE && *rounds < MOST_ROUNDS {
                            at = *start;
                        } else {
                            live = *before;
                            frames.pop();
                        }
                    }
                }
                Step::Return => return,
            }
        }
    }
}
