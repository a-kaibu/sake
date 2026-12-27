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
use super::super::{OUTPUT, TEXTURE};
use super::super::merging::{merging, testing};
use super::super::super::output::{Compare, Depths, Join, Keep, LogicOp, Merge, Mix, Side, Stencil, Test, Weight};
use crate::texel::encode::drawn_half;
use super::super::super::run::{ACROSS, LANES, Level, Machine, Register, Sampling};
use super::super::translate;
use super::{BINARY, UNARY, recipes};

mod drawing;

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

pub(super) fn register(place: Place, parts: [usize; 4]) -> Read {
    Read { value: Value::Register { place, moved: None, parts }, absolute: false, negative: false }
}

fn literal(word: u32) -> Read {
    Read { value: Value::Literal([word; 4]), absolute: false, negative: false }
}

pub(super) fn to(place: Place, mask: [bool; 4]) -> Write {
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
                };
                Step::Sample(sample)
            }
            Step::Discard(wanted, test) => Step::Discard(wanted, runtime_only(test)),
            Step::If(wanted, test, other) => Step::If(wanted, runtime_only(test), other),
            Step::Leave(wanted, test) => Step::Leave(wanted, runtime_only(test)),
            Step::Return => continue,
            other @ (Step::Else(_) | Step::EndIf | Step::Loop | Step::EndLoop(_) | Step::Store(..) | Step::Load(..) | Step::Poke(..) | Step::Fetch(..) | Step::Count(..) | Step::Meet) => other,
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
            Step::One(..) | Step::Two(..) | Step::Mad(..) | Step::IntMad(..) | Step::Product(..) | Step::Quotient(..) | Step::Choose(..) | Step::Dot(..) | Step::Sample(_) | Step::Discard(..) | Step::If(..) | Step::Else(_) | Step::EndIf | Step::Leave(..) | Step::Return | Step::Store(..) | Step::Load(..) | Step::Poke(..) | Step::Fetch(..) | Step::Count(..) | Step::Meet => made.push(step),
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
            Step::One(..) | Step::Two(..) | Step::Mad(..) | Step::IntMad(..) | Step::Product(..) | Step::Quotient(..) | Step::Choose(..) | Step::Dot(..) | Step::Sample(_) | Step::Discard(..) | Step::Leave(..) | Step::Return | Step::Store(..) | Step::Load(..) | Step::Poke(..) | Step::Fetch(..) | Step::Count(..) | Step::Meet => {}
        }
    }
}

/// 値の境を多く含む語。
pub(super) fn words() -> impl Strategy<Value = u32> {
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

/// 混ぜと試しの並びの数。
const MERGED: usize = 80;

/// 描く命令の並びの数。
const DRAWN: usize = 160;

/// 並びの番号ごとに、四つのレジスタの語を持つ。
type Words = [[[u32; 4]; 4]; LANES];

/// `output.wgsl` を呼ぶ `shade` の並び。
fn called(body: &str, inputs: &Words, want: &Words) -> String {
    let code = format!(
        "{}\n{OUTPUT}\nvar<private> inputs: array<Reg, 4>;\nvar<private> outputs: array<Reg, 4>;\nfn shade() {{ for (var l = 0u; l < 4u; l++) {{ {body} }} }}",
        include_str!("../common.wgsl"),
    );
    let inputs: Vec<u32> = inputs.iter().flatten().flatten().copied().collect();
    let want: Vec<u32> = want.iter().flat_map(|lane| lane.iter().flatten().copied().chain([0, 0])).collect();
    format!("{{\"code\":{code:?},\"steps\":{body:?},\"inputs\":{inputs:?},\"constants\":[],\"want\":{want:?}}}")
}

fn weights() -> impl Strategy<Value = Weight> {
    proptest::sample::select(vec![1u32, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 14, 15]).prop_map(|word| Weight::of(word).unwrap())
}

fn mixes() -> impl Strategy<Value = Mix> {
    (weights(), weights(), 1u32..=5).prop_map(|(source, target, join)| Mix { source, target, join: Join::of(join).unwrap() })
}

/// 混ぜ方。半分は色とアルファが一つの式。
pub(super) fn merges() -> impl Strategy<Value = Merge> {
    let pairs = prop_oneof![
        mixes().prop_map(|mix| Some([mix, mix])),
        [mixes(), mixes()].prop_map(Some),
        Just(None),
    ];
    let logic = proptest::option::of(0u32..16).prop_map(|number| number.and_then(LogicOp::of));
    (pairs, proptest::array::uniform4(shades()), proptest::array::uniform4(any::<bool>()), logic).prop_map(|(mixes, factor, mask, logic)| Merge { mixes, factor: factor.map(f32::from_bits), mask, logic })
}

/// 色の語。0 から 1 の近くと、8 ビットの境目が多い。
fn shades() -> impl Strategy<Value = u32> {
    prop_oneof![
        (-0.25f32..1.25).prop_map(f32::to_bits),
        (0u16..=255, -1i32..=1).prop_map(|(step, more)| ((f32::from(step) + 0.5) / 255.0).to_bits().wrapping_add_signed(more)),
        words(),
    ]
}

/// 一画素を混ぜて、四つの語を半精度にする。
fn merged(runner: &mut TestRunner) -> String {
    let merge = merges().new_tree(runner).unwrap().current();
    let (mut inputs, mut want) = (Words::default(), Words::default());
    for (inputs, want) in inputs.iter_mut().zip(&mut want) {
        let source: [u32; 4] = proptest::array::uniform4(shades()).new_tree(runner).unwrap().current();
        let under: [u8; 4] = any::<[u8; 4]>().new_tree(runner).unwrap().current();
        *inputs = [source, under.map(u32::from), merging(&merge), merge.factor.map(f32::to_bits)];
        want[0] = merge.bytes(source.map(f32::from_bits), under).map(u32::from);
        want[1] = source.map(drawn_half);
    }
    let body = "let merged = merged_bytes(vec4<u32>(inputs[2][0][l], inputs[2][1][l], inputs[2][2][l], inputs[2][3][l]), vec4<u32>(inputs[3][0][l], inputs[3][1][l], inputs[3][2][l], inputs[3][3][l]), vec4<u32>(inputs[0][0][l], inputs[0][1][l], inputs[0][2][l], inputs[0][3][l]), vec4<u32>(inputs[1][0][l], inputs[1][1][l], inputs[1][2][l], inputs[1][3][l])); for (var p = 0u; p < 4u; p++) { outputs[0][p][l] = merged[p]; outputs[1][p][l] = drawn_half_word(inputs[0][p][l]); }";
    called(body, &inputs, &want)
}

fn compares() -> impl Strategy<Value = Compare> {
    (1u32..=8).prop_map(|word| Compare::of(word).unwrap())
}

fn sides() -> impl Strategy<Value = Side> {
    let keep = || (1u32..=8).prop_map(|word| Keep::of(word).unwrap());
    (keep(), keep(), keep(), compares()).prop_map(|(fail, behind, pass, compare)| Side { fail, behind, pass, compare })
}

pub(super) fn tests() -> impl Strategy<Value = Test> {
    let depth = proptest::option::of((compares(), any::<bool>()));
    let stencil = proptest::option::of((any::<[u8; 2]>(), any::<u8>(), [sides(), sides()]).prop_map(|(masks, reference, sides)| Stencil { masks, reference, sides }));
    (depth, stencil).prop_map(|(depth, stencil)| Test { depth, stencil, depths: Depths::Single })
}

/// 深さの語。等しい値がよく現れる。
pub(super) fn depths() -> impl Strategy<Value = u32> {
    prop_oneof![(0u8..=4).prop_map(|step| (f32::from(step) / 4.0).to_bits()), (-0.25f32..1.25).prop_map(f32::to_bits), words()]
}

/// 一画素を、単精度の面と 16 ビットの面で試す。
fn tried(runner: &mut TestRunner) -> String {
    let test = tests().new_tree(runner).unwrap().current();
    let short = Test { stencil: None, depths: Depths::Short, ..test };
    let (mut inputs, mut want) = (Words::default(), Words::default());
    for (inputs, want) in inputs.iter_mut().zip(&mut want) {
        let (depth, old, rest, front) = (depths(), depths(), any::<u32>(), any::<bool>()).new_tree(runner).unwrap().current();
        let below = prop_oneof![proptest::sample::select(vec![0u16, 0x4000, 0x8000, 0xFFFF]), any::<u16>()].new_tree(runner).unwrap().current();
        *inputs = [[depth, u32::from(front), old, rest], [u32::from(below), 0, 0, 0], testing(&test), testing(&short)];
        let mut pixel = [0; 8];
        pixel[..4].copy_from_slice(&old.to_le_bytes());
        pixel[4..].copy_from_slice(&rest.to_le_bytes());
        let drawn = test.draw(f32::from_bits(depth), front, &mut pixel);
        let [a, b, c, d, e, f, g, h] = pixel;
        want[0] = [u32::from(drawn), u32::from_le_bytes([a, b, c, d]), u32::from_le_bytes([e, f, g, h]), 0];
        let mut pixel = below.to_le_bytes();
        let drawn = short.draw(f32::from_bits(depth), front, &mut pixel);
        want[1] = [u32::from(drawn), u32::from(u16::from_le_bytes(pixel)), 0, 0];
    }
    let body = "let single = tested_single(vec4<u32>(inputs[2][0][l], inputs[2][1][l], inputs[2][2][l], inputs[2][3][l]), inputs[0][0][l], inputs[0][1][l] != 0u, vec2<u32>(inputs[0][2][l], inputs[0][3][l])); let short_test = tested_short(vec4<u32>(inputs[3][0][l], inputs[3][1][l], inputs[3][2][l], inputs[3][3][l]), inputs[0][0][l], vec2<u32>(inputs[1][0][l], 0u)); outputs[0][0][l] = u32(single.drawn); outputs[0][1][l] = single.pixel.x; outputs[0][2][l] = single.pixel.y; outputs[1][0][l] = u32(short_test.drawn); outputs[1][1][l] = short_test.pixel.x;";
    called(body, &inputs, &want)
}

/// 一つのテクスチャを一つの取り方で標本する。
#[derive(Debug)]
pub(super) struct Sheets {
    pub(super) texture: Texture,
    pub(super) bytes: Vec<u8>,
    pub(super) sampler: Sampler,
}

impl Sampling for Sheets {
    fn sample(&self, _view: usize, _sampler: usize, at: &Register, level: Level<'_>) -> Register {
        self.texture.sample(&self.bytes, &self.sampler, at, level)
    }
}

pub(super) fn sheets() -> impl Strategy<Value = Sheets> {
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

/// 深いスタックの上に居るしるし。[`deep`] だけが作る。`recipes` はこれを受け取るので、試験の実行系の既定の
/// スタック (2 MiB) では呼べない (入れ子の並びを組む proptest は深く積む)。
pub(super) struct Deep(());

/// `act` を深いスタックの上で実行する。
pub(super) fn deep<F: FnOnce(Deep) + Send + 'static>(act: F) {
    const STACK: usize = 16 * 1024 * 1024;
    std::thread::Builder::new().stack_size(STACK).spawn(|| act(Deep(()))).unwrap().join().unwrap();
}

#[test]
fn cases_run_on_the_cpu() {
    deep(|stack| print_cases(&stack));
}

/// 全ての並びを CPU で実行して、一行で出す。
fn print_cases(stack: &Deep) {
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
        stage: Stage::Pixel, steps, temps: TEMPS, arrays: vec![ARRAY; 2], inputs: REGISTERS, outputs: REGISTERS, reads: Vec::new(), holds: Vec::new(), systems: Vec::new(),
        position: None, table: Vec::new(), buffers: vec![(0, 3), (1, 3)], pickers: Vec::new(), views: Vec::new(), depth: false, discards: false, group: [0; 3], stores: Vec::new(), bindings: Vec::new(), shared: Vec::new(),
    };
    // 整数の積と商。二つ目の書く先は出力 1。引数の符号の印も試す。
    let second = to(Place::Output(1), all);
    let flipped = |at| Read { negative: true, ..source(at) };
    let wide = [
        Step::IntMad(out, source(0), source(1), source(2)),
        Step::IntMad(out, flipped(0), source(1), flipped(2)),
        Step::Product(true, out, second, source(0), source(1)),
        Step::Product(false, out, second, source(0), source(1)),
        Step::Product(true, out, second, flipped(0), source(1)),
        Step::Quotient(out, second, source(0), source(1)),
    ];
    let count = wide.len();
    let mut cases: Vec<String> = singles.chain(wide).map(|step| case(&recipe(vec![step, Step::Return]), &constants, &inputs, &Echo, ECHO, None)).collect();
    let mut runner = TestRunner::deterministic();
    for _ in 0..RANDOM {
        let steps = shaped(&recipes(stack).new_tree(&mut runner).unwrap().current().steps);
        let inputs: Vec<u32> = (0..REGISTERS * 4 * LANES).map(|_| word.new_tree(&mut runner).unwrap().current()).collect();
        cases.push(case(&recipe(steps), &constants, &inputs, &Echo, ECHO, None));
    }
    for at in 0..SAMPLED {
        let from = sheets().new_tree(&mut runner).unwrap().current();
        let inputs: Vec<u32> = (0..REGISTERS * 4 * LANES).map(|_| coordinates().new_tree(&mut runner).unwrap().current()).collect();
        let bound = Bindings::new(&[Viewed { slot: 0, texture: &from.texture, bytes: &from.bytes }], &[(0, from.sampler)]);
        cases.push(case(&recipe(sampling(at % 2 == 0)), &constants, &inputs, &from, TEXTURE, Some(&bound)));
    }
    for _ in 0..MERGED {
        cases.push(merged(&mut runner));
        cases.push(tried(&mut runner));
    }
    for at in 0..DRAWN {
        cases.push(drawing::drawn(&mut runner, at));
    }
    let mixed = MERGED.saturating_mul(2).saturating_add(DRAWN);
    assert_eq!(cases.len(), UNARY.len().saturating_add(BINARY.len()).saturating_add(count).saturating_add(RANDOM).saturating_add(SAMPLED).saturating_add(mixed));
    println!("GPU-CASES [{}]", cases.join(","));
}
