//! CPU の実行と GPU の実行を比べる、命令の並びと入力と CPU の答え。
//!
//! 試験は全ての並びを CPU で実行し、`GPU-CASES ` の後ろに一行の JSON で出す。`sake-ci gpu` がその行を
//! `node/gpu.mjs` に渡し、Chrome の WebGPU で実行して比べる。

use proptest::prelude::*;
use proptest::strategy::ValueTree;
use proptest::test_runner::TestRunner;

use super::super::super::program::{Binary, Lod, Place, Read, Recipe, Stage, Step, Unary, Value, Write};
use super::super::super::run::{LANES, Level, Machine, Register, Sampling};
use super::super::translate;
use super::{BINARY, UNARY, recipes};

/// 乱数の並びの数。
const RANDOM: usize = 150;
/// 一時のレジスタの数。0 から 3 は乱数の命令が使い、4 からは繰り返しの深さごとの数え役。
const TEMPS: usize = 12;
/// 入力と出力のレジスタの数。
const REGISTERS: usize = 4;
/// 番号で引く並びの長さ。
const ARRAY: usize = 3;
/// 一つの繰り返しの回数。
const ROUNDS: u32 = 3;

/// 標本は座標をそのまま返す (`node/gpu.mjs` の `sample` と同じ)。
struct Echo;

impl Sampling for Echo {
    fn sample(&self, _view: usize, _sampler: usize, at: &Register, _level: Level<'_>) -> Register {
        *at
    }
}

fn register(place: Place, parts: [usize; 4]) -> Read {
    Read { value: Value::Register { place, moved: None, parts }, absolute: false, negative: false }
}

fn literal(word: u32) -> Read {
    Read { value: Value::Literal([word; 4]), absolute: false, negative: false }
}

fn to(place: Place, mask: [bool; 4]) -> Write {
    Write { place: Some(place), moved: None, mask, saturate: false }
}

/// GPU の仕様が CPU と違う答えを許すのは、定数の 0・無限大・数でない値を畳むときだけなので、定数は 0 でない正規の数にする。
fn runtime_only(read: Read) -> Read {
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
fn kept_apart(write: Write) -> Write {
    match write.place {
        Some(Place::Temp(at)) => Write { place: Some(Place::Temp(at % REGISTERS)), moved: None, ..write },
        Some(Place::Input(_)) => Write { place: Some(Place::Temp(0)), moved: None, ..write },
        _ => write,
    }
}

/// 乱数の並びを、入力を読み、必ず終わり、結果を出力に残す並びにする。
fn shaped(steps: &[Step]) -> Vec<Step> {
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
            Step::Dot(width, write, a, b) => Step::Dot(width, kept_apart(write), runtime_only(a), runtime_only(b)),
            Step::Sample(mut sample) => {
                sample.to = kept_apart(sample.to);
                sample.at = runtime_only(sample.at);
                sample.lod = match sample.lod {
                    Lod::Given(level) => Lod::Given(runtime_only(level)),
                    Lod::Slopes => Lod::Slopes,
                };
                Step::Sample(sample)
            }
            Step::Discard(wanted, test) => Step::Discard(wanted, runtime_only(test)),
            Step::If(wanted, test, other) => Step::If(wanted, runtime_only(test), other),
            Step::Leave(wanted, test) => Step::Leave(wanted, runtime_only(test)),
            Step::Return => continue,
            other @ (Step::Else(_) | Step::EndIf | Step::Loop | Step::EndLoop(_)) => other,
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
                made.push(Step::Leave(true, register(counter, [1; 4])));
            }
            Step::EndLoop(_) => {
                depth = depth.saturating_sub(1);
                made.push(step);
            }
            Step::One(..) | Step::Two(..) | Step::Mad(..) | Step::Choose(..) | Step::Dot(..) | Step::Sample(_) | Step::Discard(..) | Step::If(..) | Step::Else(_) | Step::EndIf | Step::Leave(..) | Step::Return => made.push(step),
        }
    }
    made.extend((0..REGISTERS).map(|at| Step::One(Unary::Move, to(Place::Output(at), all), register(Place::Temp(at), same))));
    made.push(Step::Return);
    land(&mut made);
    made
}

/// 飛び先を、読み手 (`reader.rs`) と同じに決める。
fn land(steps: &mut [Step]) {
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
            Step::One(..) | Step::Two(..) | Step::Mad(..) | Step::Choose(..) | Step::Dot(..) | Step::Sample(_) | Step::Discard(..) | Step::Leave(..) | Step::Return => {}
        }
    }
}

/// 値の境を多く含む語。
fn words() -> impl Strategy<Value = u32> {
    prop_oneof![
        (-64i16..64).prop_map(|eighths| (f32::from(eighths) / 8.0).to_bits()),
        proptest::sample::select(vec![0u32, 0x8000_0000, 0x3f80_0000, 0x7f80_0000, 0xff80_0000, 0x7fc0_0000, 1, 0x4f00_0000, 0xcf80_0000, 3, 31, 32, 0x00ff_ffff, 0x0100_0001, 0xffff_ffff]),
        any::<u32>(),
        (-1000.0f32..1000.0).prop_map(f32::to_bits),
    ]
}

/// 一つの並びの、JSON の一件。
fn case(code: &Recipe, constants: &[Vec<[u32; 4]>], inputs: &[u32]) -> String {
    let mut machine = Machine::new(code, constants);
    for (at, register) in machine.inputs.iter_mut().enumerate() {
        for (part, lanes) in register.iter_mut().enumerate() {
            for (lane, word) in lanes.iter_mut().enumerate() {
                *word = inputs[lane.saturating_mul(REGISTERS).saturating_add(at).saturating_mul(4).saturating_add(part)];
            }
        }
    }
    machine.run(&Echo);
    let mut want = Vec::new();
    for lane in 0..LANES {
        for register in &machine.outputs {
            want.extend(register.iter().map(|lanes| lanes[lane]));
        }
        want.extend([machine.depth[lane], machine.kept[lane]]);
    }
    let tables: Vec<Vec<u32>> = constants.iter().map(|table| table.concat()).collect();
    let steps = format!("{:?}", code.steps);
    format!("{{\"code\":{:?},\"steps\":{steps:?},\"inputs\":{inputs:?},\"constants\":{tables:?},\"want\":{want:?}}}", translate(code))
}

#[test]
fn cases_run_on_the_cpu() {
    let mut runner = TestRunner::deterministic();
    let mut drawn = |strategy: BoxedStrategy<u32>| strategy.new_tree(&mut runner).unwrap().current();
    let word = words().boxed();
    let constants: Vec<Vec<[u32; 4]>> = (0..2).map(|_| (0..ARRAY).map(|_| core::array::from_fn(|_| drawn(word.clone()))).collect()).collect();
    let inputs: Vec<u32> = (0..REGISTERS * 4 * LANES).map(|_| drawn(word.clone())).collect();
    let all = [true; 4];
    let source = |at| register(Place::Input(at), [0, 1, 2, 3]);
    let out = to(Place::Output(0), all);
    let singles = UNARY.iter().map(|op| Step::One(*op, out, source(0))).chain(BINARY.iter().map(|op| Step::Two(*op, out, source(0), source(1))));
    let recipe = |steps: Vec<Step>| Recipe {
        stage: Stage::Pixel, steps, temps: TEMPS, arrays: vec![ARRAY; 2], inputs: REGISTERS, outputs: REGISTERS, reads: Vec::new(), systems: Vec::new(),
        position: None, table: Vec::new(), buffers: vec![(0, 3), (1, 3)], pickers: Vec::new(), views: Vec::new(), depth: false, discards: false,
    };
    let mut cases: Vec<String> = singles.map(|step| case(&recipe(vec![step, Step::Return]), &constants, &inputs)).collect();
    let mut runner = TestRunner::deterministic();
    for _ in 0..RANDOM {
        let steps = shaped(&recipes().new_tree(&mut runner).unwrap().current().steps);
        let inputs: Vec<u32> = (0..REGISTERS * 4 * LANES).map(|_| word.new_tree(&mut runner).unwrap().current()).collect();
        cases.push(case(&recipe(steps), &constants, &inputs));
    }
    assert_eq!(cases.len(), UNARY.len() + BINARY.len() + RANDOM);
    println!("GPU-CASES [{}]", cases.join(","));
}
