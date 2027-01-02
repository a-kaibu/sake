//! 乱数の命令の並びを、比べられる形に整える。

use super::*;

pub(super) fn literal(word: u32) -> Read {
    Read { value: Value::Literal([word; 4]), absolute: false, negative: false }
}

/// GPU の仕様が CPU と違う答えを許すのは、定数の 0・無限大・数でない値を畳むときだけなので、定数は 0 でない正規の数にする。
pub(super) fn runtime_only(read: Read) -> Read {
    let normal = |word: u32| if matches!(f32::from_bits(word).classify(), core::num::FpCategory::Normal) { word } else { 0x3fc0_0000 };
    let value = match read.value {
        Value::Literal(words) => Value::Literal(words.map(normal)),
        // 範囲の外を読むと定数の 0 になるので、番号は中に収める。
        Value::Register { place, moved, parts } => Value::Register {
            place: match place {
                Place::Temp(at) => Place::Temp(at % REGISTERS),
                Place::Input(at) => Place::Input(at % REGISTERS),
                Place::Output(at) => Place::Output(at % REGISTERS),
                Place::Array(array, at) => Place::Array(array % 2, at % ARRAY),
                Place::Constant(slot, at) => Place::Constant(slot % 2, at % ARRAY),
                Place::Table(_) | Place::Depth => Place::Input(0),
            },
            moved,
            parts,
        },
    };
    Read { value, ..read }
}

/// 書く先が、入力と数え役を壊さないようにする。
pub(super) fn kept_apart(write: Write) -> Write {
    match write.place {
        Some(Place::Temp(at)) => Write { place: Some(Place::Temp(at % REGISTERS)), moved: None, ..write },
        Some(Place::Input(_)) => Write { place: Some(Place::Temp(0)), moved: None, ..write },
        _ => write,
    }
}

/// 乱数の並びを、入力を読み、必ず終わり、結果を出力に残す並びにする。
pub(super) fn shaped(steps: &[Step]) -> Vec<Step> {
    let all = [true; 4];
    let same = [0, 1, 2, 3];
    let mut made: Vec<Step> = (0..REGISTERS).map(|at| Step::One(Unary::Move, to(Place::Temp(at), all), register(Place::Input(at), same))).collect();
    let mut depth = 0;
    for step in steps {
        let step = match *step {
            Step::One(op, write, a) => Step::One(op, kept_apart(write), runtime_only(a)),
            Step::Two(op, write, a, b) => Step::Two(op, kept_apart(write), runtime_only(a), runtime_only(b)),
            Step::Mad(write, a, b, c) => Step::Mad(kept_apart(write), runtime_only(a), runtime_only(b), runtime_only(c)),
            Step::Choose(write, a, b, c) => Step::Choose(kept_apart(write), runtime_only(a), runtime_only(b), runtime_only(c)),
            Step::IntMad(write, a, b, c) => Step::IntMad(kept_apart(write), runtime_only(a), runtime_only(b), runtime_only(c)),
            Step::Product(signed, high, low, a, b) => Step::Product(signed, kept_apart(high), kept_apart(low), runtime_only(a), runtime_only(b)),
            Step::Quotient(quotient, rest, a, b) => Step::Quotient(kept_apart(quotient), kept_apart(rest), runtime_only(a), runtime_only(b)),
            Step::Dot(width, write, a, b) => Step::Dot(width, kept_apart(write), runtime_only(a), runtime_only(b)),
            Step::Sample(mut sample) => {
                sample.to = kept_apart(sample.to);
                sample.at = runtime_only(sample.at);
                sample.lod = match sample.lod {
                    Lod::Given(level) => Lod::Given(runtime_only(level)),
                    Lod::Slopes => Lod::Slopes,
                    Lod::Zero => Lod::Zero,
                    Lod::Biased(bias) => Lod::Biased(runtime_only(bias)),
                    Lod::Gradients(across, down) => Lod::Gradients(runtime_only(across), runtime_only(down)),
                };
                sample.reference = sample.reference.map(runtime_only);
                Step::Sample(sample)
            }
            Step::Discard(wanted, test) => Step::Discard(wanted, runtime_only(test)),
            Step::If(wanted, test, other) => Step::If(wanted, runtime_only(test), other),
            Step::Leave(exit, test) => Step::Leave(exit, test.map(|(wanted, test)| (wanted, runtime_only(test)))),
            Step::Return => continue,
            other @ (Step::Else(_) | Step::EndIf | Step::Loop | Step::EndLoop(_) | Step::Store(..) | Step::Load(..) | Step::Poke(..) | Step::Fetch(..) | Step::Texel(_) | Step::Size(_) | Step::Gather(_) | Step::Count(..) | Step::Length(..) | Step::Meet | Step::Atomic(..) | Step::Insert(..) | Step::Extract(..) | Step::SinCos(..)) => other,
        };
        match step {
            Step::Loop => {
                let counter = Place::Temp(REGISTERS.saturating_add(depth));
                let first = [true, false, false, false];
                depth = depth.saturating_add(1);
                made.push(Step::One(Unary::Move, to(counter, first), literal(0)));
                made.push(step);
                made.push(Step::Two(Binary::AddInt, to(counter, first), register(counter, [0; 4]), literal(1)));
                made.push(Step::Two(Binary::AtLeastInt, to(counter, [false, true, false, false]), register(counter, [0; 4]), literal(ROUNDS)));
                made.push(Step::Leave(Exit::Loop, Some((true, register(counter, [1; 4])))));
            }
            Step::EndLoop(_) => {
                depth = depth.saturating_sub(1);
                made.push(step);
            }
            Step::One(..) | Step::Two(..) | Step::Mad(..) | Step::IntMad(..) | Step::Product(..) | Step::Quotient(..) | Step::SinCos(..) | Step::Choose(..) | Step::Dot(..) | Step::Sample(_) | Step::Discard(..) | Step::If(..) | Step::Else(_) | Step::EndIf | Step::Leave(..) | Step::Return | Step::Store(..) | Step::Load(..) | Step::Poke(..) | Step::Fetch(..) | Step::Texel(_) | Step::Size(_) | Step::Gather(_) | Step::Count(..) | Step::Length(..) | Step::Meet | Step::Atomic(..) | Step::Insert(..) | Step::Extract(..) => made.push(step),
        }
    }
    made.extend((0..REGISTERS).map(|at| Step::One(Unary::Move, to(Place::Output(at), all), register(Place::Temp(at), same))));
    made.push(Step::Return);
    land(&mut made);
    made
}

/// 飛び先を、読み手 (`reader.rs`) と同じに決める。
pub(super) fn land(steps: &mut [Step]) {
    let mut open: Vec<usize> = Vec::new();
    for at in 0..steps.len() {
        match steps[at] {
            Step::If(..) | Step::Loop => open.push(at),
            Step::Else(_) => {
                let start = open.pop().unwrap();
                if let Step::If(_, _, target) = &mut steps[start] {
                    *target = at;
                }
                open.push(at);
            }
            Step::EndIf => {
                let start = open.pop().unwrap();
                if let Step::If(_, _, target) | Step::Else(target) = &mut steps[start] {
                    *target = at;
                }
            }
            Step::EndLoop(_) => {
                let start = open.pop().unwrap();
                steps[at] = Step::EndLoop(start.saturating_add(1));
            }
            Step::One(..) | Step::Two(..) | Step::Mad(..) | Step::IntMad(..) | Step::Product(..) | Step::Quotient(..) | Step::SinCos(..) | Step::Choose(..) | Step::Dot(..) | Step::Sample(_) | Step::Discard(..) | Step::Leave(..) | Step::Return | Step::Store(..) | Step::Load(..) | Step::Poke(..) | Step::Fetch(..) | Step::Texel(_) | Step::Size(_) | Step::Gather(_) | Step::Count(..) | Step::Length(..) | Step::Meet | Step::Atomic(..) | Step::Insert(..) | Step::Extract(..) => {}
        }
    }
}
