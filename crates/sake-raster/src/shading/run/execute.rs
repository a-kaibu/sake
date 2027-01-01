//! 命令を順に実行する。

use super::*;
use crate::shading::wave;
use crate::shading::sizes;

/// 進めるのを止めた訳。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::shading) enum Pause {
    /// 終わりまで進んだ。
    Done,
    /// 組の待ち合わせに着いた。
    Met,
}

impl Machine<'_> {
    /// 標本の命令 `sample`。
    ///
    /// # 契約
    /// - 後: 並べ替えた標本を書いた @test(sake::guests d3d11draw::the_default_host_matches_windows)
    pub(super) fn sample<S: Sampling>(&mut self, sample: &Sample, live: &Lane, from: &S) {
        let at = self.register(&sample.at);
        let reference = sample.reference.map(|reference| self.read(&reference, 0));
        let reference = reference.as_ref();
        let found = match &sample.lod {
            Lod::Slopes => from.sample(sample.view, sample.sampler, &at, Level::Slopes, reference, sample.moved),
            Lod::Given(level) => from.sample(sample.view, sample.sampler, &at, Level::Given(&self.read(level, 0)), reference, sample.moved),
            Lod::Zero => from.sample(sample.view, sample.sampler, &at, Level::Given(&NONE), reference, sample.moved),
            Lod::Biased(bias) => from.sample(sample.view, sample.sampler, &at, Level::Biased(&self.read(bias, 0)), reference, sample.moved),
            Lod::Gradients(across, down) => from.sample(sample.view, sample.sampler, &at, Level::Gradients(&self.register(across), &self.register(down)), reference, sample.moved),
        };
        let made = sample.parts.map(|part| found.get(part).copied().absent(Absent::PastEnd, NONE));
        self.write(&sample.to, &made, live);
    }

    /// テクセルを読む命令 `load`。
    ///
    /// # 契約
    /// - 後: ずれを足した番地のテクセルを並べ替えて書いた。枚の並びでも立体でもない資源の奥行きの番地は読まない @test(sake::guests d3d11fetch::the_default_host_matches_windows)
    fn load_texel<S: Sampling>(&mut self, load: &TexelLoad, live: &Lane, from: &S) {
        let [across, down, deep] = load.offset;
        let mut at = [0, 1, 2, 3].map(|part| self.integer(&load.at, part));
        let moves = [across, down, if load.form == Form::Volume { deep } else { 0 }];
        for (at, moved) in at.iter_mut().zip(moves) {
            for at in at.iter_mut() {
                *at = at.wrapping_add_signed(moved);
            }
        }
        if load.form == Form::Plane {
            let [_, _, deep, _] = &mut at;
            *deep = NONE;
        }
        let found = from.texel(load.view, &at);
        let made = load.parts.map(|part| found.get(part).copied().absent(Absent::PastEnd, NONE));
        self.write(&load.to, &made, live);
    }

    /// 大きさを読む命令 `ask`。
    ///
    /// # 契約
    /// - 後: 画素ごとの段の大きさを並べ替えて書いた @test(sake::guests d3d11sizes::the_default_host_matches_windows)
    fn size<S: Sampling>(&mut self, ask: &SizeAsk, live: &Lane, from: &S) {
        let levels = self.integer(&ask.level, 0);
        let found: [[u32; PARTS]; LANES] = levels.map(|level| sizes::answer(ask.form, ask.answer, from.extent(ask.view, level)));
        let made = ask.parts.map(|part| found.map(|words| words.get(part).copied().absent(Absent::PastEnd, 0)));
        self.write(&ask.to, &made, live);
    }

    /// 入力から終わりまで進める。
    ///
    /// # 契約
    /// - 後: 出力・深さ・捨てていない並びは、全ての並びを別々に進めたものと同じ @test(a_shader_runs_every_lane) @test(sake::guests d3d11draw::the_default_host_matches_windows)
    pub(in crate::shading) fn run<S: Sampling>(&mut self, from: &S) {
        self.begin();
        // 一つの組の糸だけで動くので、待ち合わせはすぐに先へ進む。
        while self.resume(from) == Pause::Met {}
    }

    /// 初めの命令から進められるようにする。
    ///
    /// # 契約
    /// - 後: 続いている並びは動かす並び。捨てた並びは無い @test(a_shader_runs_every_lane)
    pub(in crate::shading) fn begin(&mut self) {
        self.live = self.active;
        self.kept = ALL;
        self.frames.clear();
        self.next = 0;
    }

    /// 次の組の待ち合わせか終わりまで進める。
    ///
    /// # 契約
    /// - 後: 待ち合わせに着けば `Met` で、次に呼ぶとその先から進む。終われば `Done` @test(a_compute_group_waits_at_a_barrier)
    pub(in crate::shading) fn resume<S: Sampling>(&mut self, from: &S) -> Pause {
        let mut live = self.live;
        let mut frames = core::mem::take(&mut self.frames);
        let mut at = self.next;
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
                Step::SinCos(sine, cosine, from) => self.both([sine, cosine], &live, |machine, part| {
                    let angle = machine.read(from, part);
                    [each(&angle, |word| wave::sine_cosine(word)[0]), each(&angle, |word| wave::sine_cosine(word)[1])]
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
                Step::Texel(load) => self.load_texel(load, &live, from),
                Step::Size(ask) => self.size(ask, &live, from),
                Step::Store(slot, at, value) => {
                    let element = self.integer(at, 0);
                    let value = self.integer(value, 0);
                    if let Ok(slot) = u32::try_from(*slot) {
                        for ((live, element), value) in live.iter().zip(element).zip(value) {
                            if *live != 0 {
                                self.bank.store(Space::Written, slot, element.saturating_mul(4), value);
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
                Step::Loop => frames.push(Frame::Loop(live, 0, NONE)),
                Step::Leave(exit, test) => {
                    let leaving = match test {
                        Some((wanted, test)) => pair(&live, &self.passes(*wanted, test), |live, passed| live & passed),
                        None => live,
                    };
                    leave(*exit, &leaving, &mut live, &mut frames);
                }
                Step::EndLoop(start) => {
                    if let Some(Frame::Loop(before, rounds, rounded)) = frames.last_mut() {
                        *rounds = rounds.saturating_add(1);
                        // 次の回へ移った画素は、ここから続く。
                        live = pair(&live, rounded, |live, rounded| live | rounded);
                        *rounded = NONE;
                        if live != NONE && *rounds < MOST_ROUNDS {
                            at = *start;
                        } else {
                            live = *before;
                            frames.pop();
                        }
                    }
                }
                Step::Atomic(op, to, source, [index, offset], compare, value) => self.atomic(*op, to.as_ref(), source, [index, offset, value], compare.as_ref(), &live),
                Step::Insert(to, width, offset, value, base) => self.parts(to, &live, |machine, part| {
                    let field = pair(&machine.integer(width, part), &machine.integer(offset, part), field_mask);
                    let moved = pair(&machine.integer(value, part), &machine.integer(offset, part), u32::wrapping_shl);
                    select(&field, &moved, &machine.integer(base, part))
                }),
                Step::Extract(signed, to, width, offset, value) => self.parts(to, &live, |machine, part| {
                    let shifts = pair(&machine.integer(width, part), &machine.integer(offset, part), bits::extract_shifts);
                    pair(&machine.integer(value, part), &shifts, |value, shifts| bits::extract(*signed, value, shifts))
                }),
                Step::Meet => {
                    self.live = live;
                    self.frames = frames;
                    self.next = at;
                    return Pause::Met;
                }
                Step::Return => break,
            }
        }
        // 終わった後にもう一度呼んでも、何も進めない。
        self.next = code.steps.len();
        Pause::Done
    }
}

/// 続いている画素のうち `leaving` を、`exit` の先まで止める。
fn leave(exit: Exit, leaving: &Lane, live: &mut Lane, frames: &mut [Frame]) {
    let stay = |lane: &mut Lane| *lane = pair(lane, leaving, |lane, leaving| lane & !leaving);
    stay(live);
    // 先までの間の条件と繰り返しを抜けても、出た画素は続かない。
    for frame in frames.iter_mut().rev() {
        match frame {
            Frame::If(before, rest) => {
                stay(before);
                stay(rest);
            }
            Frame::Loop(before, _, rounded) => match exit {
                Exit::Loop => break,
                Exit::Round => {
                    *rounded = pair(rounded, leaving, |rounded, leaving| rounded | leaving);
                    break;
                }
                Exit::Shader => {
                    stay(before);
                    stay(rounded);
                }
            },
        }
    }
}

#[cfg(test)]
mod tests {
    use proptest::prelude::*;

    use super::*;

    proptest! {
        #[test]
        fn leaving_lanes_stop_up_to_the_exit(lanes in any::<[u32; 4]>(), exit in prop_oneof![Just(Exit::Loop), Just(Exit::Round), Just(Exit::Shader)]) {
            let [leaving, inside, outside, rounded] = lanes.map(|bits| core::array::from_fn(|at| if bits & (1 << at) == 0 { 0 } else { u32::MAX }));
            let without = |lane: Lane| pair(&lane, &leaving, |lane, leaving| lane & !leaving);
            let mut live = inside;
            let mut frames = vec![Frame::Loop(outside, 0, rounded), Frame::If(inside, outside)];
            leave(exit, &leaving, &mut live, &mut frames);
            prop_assert_eq!(live, without(inside));
            let [Frame::Loop(before, _, after), Frame::If(first, rest)] = frames.as_slice() else { panic!("frames") };
            prop_assert_eq!((*first, *rest), (without(inside), without(outside)));
            let returned = exit == Exit::Shader;
            prop_assert_eq!(*before, if returned { without(outside) } else { outside });
            let next = match exit {
                Exit::Loop => rounded,
                Exit::Round => pair(&rounded, &leaving, |rounded, leaving| rounded | leaving),
                Exit::Shader => without(rounded),
            };
            prop_assert_eq!(*after, next);
        }
    }
}
