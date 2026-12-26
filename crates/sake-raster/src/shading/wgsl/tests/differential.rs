//! CPU の実行と GPU の実行を比べる、命令の並びと入力と CPU の答え。
//!
//! 試験は全ての並びを CPU で実行し、`GPU-CASES ` の後ろに一行の JSON で出す。`sake-ci gpu` がその行を
//! `node/gpu.mjs` に渡し、Chrome の WebGPU で実行して比べる。

use proptest::prelude::*;
use proptest::strategy::ValueTree;
use proptest::test_runner::TestRunner;

use crate::fixed3d::Block;
use super::super::super::contents::Contents;
use super::super::super::paint::Slab;
use super::super::super::program::{Binary, Lod, Place, Read, Recipe, Sample, Stage, Step, Unary, Value, Write};
use super::super::super::texture::{Reach, Sampler, Texels, Texture};
use super::super::bindings::{Bindings, Viewed};
use super::super::TEXTURE;
use super::super::super::run::{ACROSS, LANES, Level, Machine, Register, Sampling};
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
/// 標本の並びの数。
const SAMPLED: usize = 120;
/// 標本を取らない並びの `sample`: 座標をそのまま返す。
const ECHO: &str = "fn sample(view: u32, sampler_: u32, at: Reg, given: bool, level: vec4<u32>) -> Reg { return at; }";

/// GPU の組 `quad` の並び `lane` (左上・右上・左下・右下の順) にあたる、CPU の並びの番号。
const fn cpu_lane(quad: usize, lane: usize) -> usize {
    quad.saturating_mul(2).saturating_add(lane % 2).saturating_add(if lane < 2 { 0 } else { ACROSS })
}

/// 標本は座標をそのまま返す ([`ECHO`] と同じ)。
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

/// 一つの並びの、JSON の一件。`inputs` は GPU の並びの順。
fn case<S: Sampling>(code: &Recipe, constants: &[Vec<[u32; 4]>], inputs: &[u32], from: &S, sample: &str, bound: Option<&Bindings>) -> String {
    let mut machine = Machine::new(code, constants);
    let places: Vec<usize> = (0..LANES).map(|at| cpu_lane(at / 4, at % 4)).collect();
    for (at, register) in machine.inputs.iter_mut().enumerate() {
        for (part, lanes) in register.iter_mut().enumerate() {
            for (gpu, cpu) in places.iter().enumerate() {
                lanes[*cpu] = inputs[gpu.saturating_mul(REGISTERS).saturating_add(at).saturating_mul(4).saturating_add(part)];
            }
        }
    }
    machine.run(from);
    let mut want = Vec::new();
    for cpu in places {
        for register in &machine.outputs {
            want.extend(register.iter().map(|lanes| lanes[cpu]));
        }
        want.extend([machine.depth[cpu], machine.kept[cpu]]);
    }
    let tables: Vec<Vec<u32>> = constants.iter().map(|table| table.concat()).collect();
    let steps = format!("{:?}", code.steps);
    let code = format!("{}\n{sample}", translate(code));
    let textures = bound.map_or_else(String::new, |bound| format!(",\"texels\":{:?},\"tables\":{:?}", bound.texels, bound.tables));
    format!("{{\"code\":{code:?},\"steps\":{steps:?},\"inputs\":{inputs:?},\"constants\":{tables:?},\"want\":{want:?}{textures}}}")
}

/// 一つのテクスチャを一つの取り方で標本する。
#[derive(Debug)]
struct Sheets {
    texture: Texture,
    bytes: Vec<u8>,
    sampler: Sampler,
}

impl Sampling for Sheets {
    fn sample(&self, _view: usize, _sampler: usize, at: &Register, level: Level<'_>) -> Register {
        self.texture.sample(&self.bytes, &self.sampler, at, level)
    }
}

fn sheets() -> impl Strategy<Value = Sheets> {
    let texels = proptest::sample::select(vec![
        Texels::Rgba, Texels::Bgra, Texels::Alpha, Texels::Word, Texels::Single, Texels::Packed(Block::Cut), Texels::Packed(Block::Listed), Texels::Packed(Block::Mixed),
    ]);
    let size = (1u16..7, 1u16..7, 1usize..4);
    let blends = proptest::array::uniform3(any::<bool>());
    let reaches = proptest::array::uniform2(proptest::sample::select(vec![Reach::Wrap, Reach::Mirror, Reach::Clamp, Reach::Border, Reach::Once]));
    let range = (-2.0f32..3.0, -1.0f32..6.0);
    let border = proptest::array::uniform4(-0.5f32..1.5);
    (texels, size, blends, reaches, (-2.0f32..2.0, range), border, proptest::collection::vec(any::<u8>(), 2048)).prop_map(
        |(texels, (width, height, count), blends, reach, (bias, (least, most)), border, noise)| {
            let (mut levels, mut offset) = (Vec::new(), 0usize);
            for level in 0..count {
                let (width, height) = ((width >> level).max(1), (height >> level).max(1));
                let (row, rows) = match texels {
                    Texels::Rgba | Texels::Bgra | Texels::Single => (usize::from(width).saturating_mul(4), usize::from(height)),
                    Texels::Word => (usize::from(width).saturating_mul(2), usize::from(height)),
                    Texels::Alpha => (usize::from(width), usize::from(height)),
                    Texels::Packed(kind) => (usize::from(width.div_ceil(4)).saturating_mul(kind.size()), usize::from(height.div_ceil(4))),
                };
                levels.push(Slab { offset, row, width, height });
                offset = offset.saturating_add(row.saturating_mul(rows));
            }
            let bytes = noise.iter().copied().take(offset).collect();
            let texture = Texture { memory: Contents::of(Vec::new()), texels, levels };
            Sheets { texture, bytes, sampler: Sampler { blends, reach, bias, range: [least, most], border } }
        },
    )
}

/// 座標と段の語。テクスチャの中と外の近くが多い。
fn coordinates() -> impl Strategy<Value = u32> {
    prop_oneof![(-40i16..72).prop_map(|step| (f32::from(step) / 32.0).to_bits()), (-2.0f32..3.0).prop_map(f32::to_bits)]
}

/// 標本一つの並び。
fn sampling(given: bool) -> Vec<Step> {
    let lod = if given { Lod::Given(register(Place::Input(1), [0; 4])) } else { Lod::Slopes };
    let sample = Sample { to: to(Place::Output(0), [true; 4]), at: register(Place::Input(0), [0, 1, 2, 3]), view: 0, parts: [0, 1, 2, 3], sampler: 0, lod };
    vec![Step::Sample(sample), Step::Return]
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
    let mut cases: Vec<String> = singles.map(|step| case(&recipe(vec![step, Step::Return]), &constants, &inputs, &Echo, ECHO, None)).collect();
    let mut runner = TestRunner::deterministic();
    for _ in 0..RANDOM {
        let steps = shaped(&recipes().new_tree(&mut runner).unwrap().current().steps);
        let inputs: Vec<u32> = (0..REGISTERS * 4 * LANES).map(|_| word.new_tree(&mut runner).unwrap().current()).collect();
        cases.push(case(&recipe(steps), &constants, &inputs, &Echo, ECHO, None));
    }
    for at in 0..SAMPLED {
        let from = sheets().new_tree(&mut runner).unwrap().current();
        let inputs: Vec<u32> = (0..REGISTERS * 4 * LANES).map(|_| coordinates().new_tree(&mut runner).unwrap().current()).collect();
        let bound = Bindings::new(&[Viewed { slot: 0, texture: &from.texture, bytes: &from.bytes }], &[(0, from.sampler)]);
        cases.push(case(&recipe(sampling(at % 2 == 0)), &constants, &inputs, &from, TEXTURE, Some(&bound)));
    }
    assert_eq!(cases.len(), UNARY.len().saturating_add(BINARY.len()).saturating_add(RANDOM).saturating_add(SAMPLED));
    println!("GPU-CASES [{}]", cases.join(","));
}
