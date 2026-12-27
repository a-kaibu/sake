//! 命令の語から塗った画素までを通す試験。

use std::rc::Rc;

use proptest::prelude::*;

use super::compute::{Bank, Window, group};
use super::contents::Contents;
use super::mesh::{Cull, Viewport};
use super::output::{Compare, Depths, Merge, Test};
use super::paint::{Action, Draw, Element, Field, Fill, Pixels, Program, Stream, Slab};
use super::program::reader::parse;
use super::program::{PARTS, Place, Recipe, Stage, Step, Write};
use super::run::{LANES, Level, Machine, NONE, Register, Sampling, signed_high, unsigned_high};
use super::texture::{Reach, Sampler, Texels, Texture};
use crate::fixed3d::Block;

/// 全ての要素を書く引数の印。
const ALL: u32 = 0xF;
/// 並べ替えない読む引数の印。
const SAME: u32 = 0xE4;

/// 命令 `code` と、続く語。
fn op(code: u32, rest: &[&[u32]]) -> Vec<u32> {
    let rest = rest.concat();
    let len = u32::try_from(rest.len()).unwrap().strict_add(1);
    [vec![code | len << 24], rest].concat()
}

/// 種類 `kind` の `at` 番のレジスタの、要素 `mask` を書く引数。
fn to(kind: u32, at: u32, mask: u32) -> [u32; 2] {
    [2 | mask << 4 | kind << 12 | 1 << 20, at]
}

/// 種類 `kind` の `at` 番のレジスタを、要素の並び `order` で読む引数。
fn from(kind: u32, at: u32, order: u32) -> [u32; 2] {
    [2 | 1 << 2 | order << 4 | kind << 12 | 1 << 20, at]
}

/// 即値の引数。
fn literal(words: [u32; 4]) -> Vec<u32> {
    [vec![2 | 4 << 12], words.to_vec()].concat()
}

/// 口だけを指す引数。
fn slot(kind: u32, at: u32) -> [u32; 2] {
    [kind << 12 | 1 << 20, at]
}

/// 段 `stage` の命令 `ops` の、命令の区画の語。
fn words(stage: u32, ops: &[Vec<u32>]) -> Vec<u32> {
    let body = ops.concat();
    [vec![stage << 16 | 0x40, u32::try_from(body.len()).unwrap().strict_add(2)], body].concat()
}

/// 位置の 0 番と値の 1 番の入力を、そのまま渡す頂点シェーダー。
fn passes() -> Recipe {
    parse(Stage::Vertex, &words(1, &[
        op(95, &[&to(1, 0, ALL)]), op(95, &[&to(1, 1, ALL)]), op(103, &[&to(2, 0, ALL), &[1]]), op(101, &[&to(2, 1, ALL)]),
        op(54, &[&to(2, 0, ALL), &from(1, 0, SAME)]), op(54, &[&to(2, 1, ALL), &from(1, 1, SAME)]), op(62, &[]),
    ])).unwrap()
}

/// 1 番の入力の xy で、0 番のテクスチャを標本する画素シェーダーの命令。
fn samples() -> Vec<Vec<u32>> {
    vec![
        op(90, &[&slot(6, 0)]), op(0x58 | 3 << 11, &[&slot(7, 0), &[0x5555]]), op(0x62 | 2 << 11, &[&to(1, 1, 3)]), op(101, &[&to(2, 0, ALL)]),
        op(69, &[&to(2, 0, ALL), &from(1, 1, SAME), &from(7, 0, SAME), &slot(6, 0)]), op(62, &[]),
    ]
}

/// 詰めた面。
fn surface(width: u16, height: u16) -> Slab {
    Slab { offset: 0, row: usize::from(width) * 4, width, height }
}

/// `width`×`height` の描く先の全てを覆う、縦に反転しない二つの三角形で `pixel` を描く。
fn square(pixel: Recipe, textures: Vec<(u32, Texture)>, constants: Vec<(u32, Vec<[u32; 4]>)>, [width, height]: [u16; 2]) -> Draw {
    let corners = [[-1.0f32, 1.0, 0.0, 0.0], [1.0, 1.0, 1.0, 0.0], [-1.0, -1.0, 0.0, 1.0], [1.0, -1.0, 1.0, 1.0]];
    let mut bytes = Vec::new();
    for value in corners.concat() {
        bytes.extend(value.to_le_bytes());
    }
    Draw {
        vertex: Program::new(Rc::new(passes()), Vec::new()),
        pixel: Program::new(Rc::new(pixel), constants),
        textures,
        samplers: vec![(0, Sampler { blends: [false; 3], reach: [Reach::Clamp; 2], bias: 0.0, range: [0.0, 9.0], border: [0.0; 4] })],
        elements: vec![Element { register: 0, stream: 0, offset: 0, field: Field::Singles(2) }, Element { register: 1, stream: 0, offset: 8, field: Field::Singles(2) }],
        streams: vec![Stream { bytes, stride: 16 }],
        indices: vec![0, 1, 2, 2, 1, 3],
        view: Viewport { corner: [0.0; 2], size: [f32::from(width), f32::from(height)], depths: [0.0, 1.0] },
        bounds: [0..width, 0..height],
        cull: Cull::None,
        counter: false,
        clips: true,
        color: (surface(width, height), Pixels::Rgba),
        merge: Merge { mixes: None, factor: [0.0; 4], mask: [true; 4], logic: None },
        deep: None,
        numbering: crate::shading::paint::Numbering::default(),
    }
}

/// 一つの描く先への命令を溜めた中身。
fn over(target: Contents, covers: bool, action: Action) -> Contents {
    Contents::painted(vec![target], &[covers], action).remove(0)
}

/// 全てのバイトを `value` で塗る命令。
fn fill(value: u8) -> Action {
    Action::Fill(0, Rc::new(Fill { surfaces: vec![surface(2, 2)], pixel: vec![value; 4], mask: vec![0xFF; 4] }))
}

/// 塗りつぶしは、覆いの無いビットと面の外の行の余りを変えない。
#[test]
fn fills_keep_the_masked_bits() {
    let part = Slab { offset: 4, row: 12, width: 2, height: 2 };
    let action = Action::Fill(0, Rc::new(Fill { surfaces: vec![part, Slab { offset: 100, ..part }], pixel: vec![0xAA; 4], mask: vec![0xFF, 0x0F, 0, 0xFF] }));
    let made = over(Contents::of(vec![0x11; 28]), false, action).bytes();
    let pixel = [0xAA, 0x1A, 0x11, 0xAA];
    assert_eq!(made[..], [vec![0x11; 4], pixel.repeat(2), vec![0x11; 4], pixel.repeat(2), vec![0x11; 4]].concat());
}

/// 溜めた命令は順に塗られ、写しは後の命令で変わらず、塗り替えた前の中身は手放す。
#[test]
fn passes_paint_only_what_is_read() {
    let first = Contents::of(vec![0; 16]);
    let one = over(first.clone(), false, fill(1));
    let kept = one.clone();
    let two = over(one, false, fill(2));
    assert_eq!((two.size(), two.depth(), kept.depth()), (16, 2, 1));
    let three = over(two, false, fill(3));
    // 写しの無い列には、同じ列に続けて足す。
    assert_eq!(three.depth(), 2);
    assert_eq!([&first, &kept, &three].map(|contents| contents.bytes()[..].to_vec()), [vec![0; 16], vec![1; 16], vec![3; 16]]);
    let mut covered = over(three, true, fill(4));
    assert_eq!((covered.size(), covered.depth()), (16, 1));
    covered.change(|bytes| bytes[0] = 9);
    assert_eq!((covered.depth(), covered.bytes()[..2].to_vec(), Contents::of(Vec::new()).size()), (0, vec![9, 4], 0));
}

/// 塗っていない列が長く続くと塗る。
#[test]
fn long_chains_are_painted() {
    let (mut contents, mut copies, mut deepest) = (Contents::of(vec![0; 16]), Vec::new(), 0);
    for value in 1..=100 {
        contents = over(contents, false, fill(value));
        copies.push(contents.clone());
        deepest = deepest.max(contents.depth());
    }
    assert_eq!((deepest, contents.bytes()[0], copies[63].bytes()[0], copies[64].depth()), (64, 100, 64, 0));
}

/// 頂点の無い要素は 0・0・0・1、バイトの外は 0。
#[test]
fn vertex_fields_fill_the_missing_parts() {
    let one = 1.0f32.to_bits();
    let bytes: Vec<u8> = [5u32, 6, 7].iter().flat_map(|word| word.to_le_bytes()).collect();
    assert_eq!(super::paint::field(&bytes, Field::Singles(2)), [5, 6, 0, one]);
    assert_eq!(super::paint::field(&bytes, Field::Singles(4)), [5, 6, 7, 0]);
    assert_eq!(super::paint::field(&[255, 0, 51], Field::Bytes), [one, 0, 0.2f32.to_bits(), 0]);
}

/// 描いただけで塗っていない描く先を標本して、同じ絵を描く。
#[test]
fn a_drawn_square_samples_an_unpainted_target() {
    let constant = parse(Stage::Pixel, &words(0, &[
        op(89, &[&[2 | 1 << 2 | SAME << 4 | 8 << 12 | 2 << 20, 1, 2]]), op(101, &[&to(2, 0, ALL)]),
        op(54, &[&to(2, 0, ALL), &[2 | 1 << 2 | SAME << 4 | 8 << 12 | 2 << 20, 1, 1]]), op(62, &[]),
    ])).unwrap();
    let color = [1.0f32, 0.0, 0.2, 1.0].map(f32::to_bits);
    let mut half = square(constant, Vec::new(), vec![(1, vec![[0; 4], color])], [4, 2]);
    half.bounds = [1..4, 0..1];
    assert!(!half.covers());
    let source = over(Contents::of(vec![7; 32]), false, Action::Draw(Rc::new(half)));
    let expected = [vec![7; 4], [255, 0, 51, 255].repeat(3), vec![7; 16]].concat();
    let texture = Texture { memory: source, texels: Texels::Rgba, levels: vec![surface(4, 2)] };
    let copy = Rc::new(square(parse(Stage::Pixel, &words(0, &samples())).unwrap(), vec![(0, texture)], Vec::new(), [4, 2]));
    assert!(copy.covers());
    let made = over(Contents::of(vec![0; 32]), copy.covers(), Action::Draw(Rc::clone(&copy)));
    assert_eq!((made.depth(), &made.bytes()[..]), (2, &expected[..]));
    // 深さの試しで落ちる画素は塗らず、深さも変えない。
    let mut hidden = Rc::try_unwrap(copy).unwrap_or_else(|_| square(passes(), Vec::new(), Vec::new(), [4, 2]));
    hidden.deep = Some((Slab { row: 32, ..surface(4, 2) }, Test { depths: Depths::Single, depth: Some((Compare::Greater, true)), stencil: None }));
    assert!(!hidden.covers());
    let targets = Contents::painted(vec![Contents::of(vec![3; 32]), Contents::of(vec![0; 64])], &[false; 2], Action::Draw(Rc::new(hidden)));
    assert!(targets[0].bytes().iter().all(|byte| *byte == 3) && targets[1].bytes().iter().all(|byte| *byte == 0));
}

/// d3dcompiler_47 が `[numthreads(4,1,1)] o[id.x] = id.x * 3 + 1` を cs_5_0 でコンパイルした命令の語 (guest/d3d11compute.c の TRIPLE)。
const TRIPLE: [u32; 30] = [
    0x0005_0050, 0x0000_001e, 0x0100_086a, 0x0400_089c, 0x0011_e000, 0x0000_0000, 0x0000_4444, 0x0200_005f, 0x0002_0012, 0x0200_0068, 0x0000_0001, 0x0400_009b, 0x0000_0004, 0x0000_0001, 0x0000_0001, 0x0800_0023,
    0x0010_0012, 0x0000_0000, 0x0002_000a, 0x0000_4001, 0x0000_0003, 0x0000_4001, 0x0000_0001, 0x0600_00a4, 0x0011_e0f2, 0x0000_0000, 0x0002_0006, 0x0010_0006, 0x0000_0000, 0x0100_003e,
];

/// 計算のシェーダーの宣言と、組の糸が順に書く値。
#[test]
fn a_compute_shader_is_read() {
    let code = parse(Stage::Compute, &TRIPLE).unwrap();
    assert_eq!(code.stores(), [0]);
    let program = Program::new(Rc::new(code), Vec::new());
    let mut bank = Bank { read: Vec::new(), written: vec![Window { slot: 0, bytes: vec![0; 48], count: 0 }] };
    group(&program, [2, 0, 0], &mut bank);
    let words: Vec<u32> = bank.written[0].bytes.as_chunks::<4>().0.iter().map(|word| u32::from_le_bytes(*word)).collect();
    assert_eq!(words, [0, 0, 0, 0, 0, 0, 0, 0, 25, 28, 31, 34]);
    // 版は 5.0、組の糸の数は 1 から 1024 個。
    let mut version = TRIPLE;
    version[0] = 0x40;
    let mut none = TRIPLE;
    none[12] = 0;
    let mut many = TRIPLE;
    (many[12], many[13]) = (64, 64);
    assert!([version, none, many].iter().all(|words| parse(Stage::Compute, words).is_none()));
}

/// 語を読んだシェーダーの宣言と、受けない語。
#[test]
fn the_used_shaders_are_read() {
    let good = words(0, &samples());
    let code = parse(Stage::Pixel, &good).unwrap();
    assert_eq!((code.views(), code.samplers(), code.constants().len(), code.steps.len()), (&[0][..], &[0][..], 0, 2));
    assert_eq!(code.reads, [(1, 0), (1, 1)]);
    let mut version = good.clone();
    version[0] = 0x50;
    let mut length = good.clone();
    length[1] += 1;
    let mut unknown = good.clone();
    unknown[2] = 0x7FF | 2 << 24;
    let open = words(0, &samples()[..5]);
    for bad in [&version[..], &length, &unknown, &open, &good[..good.len() - 1], &[]] {
        assert!(parse(Stage::Pixel, bad).is_none());
    }
}

/// 入力の x まで数える輪と、z で分ける枝と、y が 0 でない並びを捨てる命令。
fn counts() -> Vec<u32> {
    words(0, &[
        op(0x62 | 2 << 11, &[&to(1, 0, 7)]), op(101, &[&to(2, 0, ALL)]), op(104, &[&[2]]),
        op(54, &[&to(0, 0, ALL), &literal([0; 4])]),
        op(48, &[]),
        op(33, &[&to(0, 1, 1), &from(0, 0, 0), &from(1, 0, 0)]),
        op(3 | 1 << 18, &[&[2 | 2 << 2 | 1 << 20, 1]]),
        op(30, &[&to(0, 0, 3), &from(0, 0, SAME), &literal([1, 2, 0, 0])]),
        op(22, &[]),
        op(31 | 1 << 18, &[&[2 | 2 << 2 | 2 << 4 | 1 << 12 | 1 << 20, 0]]),
        op(54, &[&to(2, 0, ALL), &from(0, 0, SAME)]),
        op(18, &[]),
        op(54, &[&to(2, 0, ALL), &literal([9; 4])]),
        op(21, &[]),
        op(0x0D | 1 << 18, &[&[2 | 2 << 2 | 1 << 4 | 1 << 12 | 1 << 20, 0]]),
        op(62, &[]),
    ])
}

/// 枝の飛ぶ先は、閉じる命令の次で決まる。
#[test]
fn jumps_meet_their_ends() {
    let code = parse(Stage::Pixel, &counts()).unwrap();
    let jumps: Vec<usize> = code.steps.iter().filter_map(|step| if let Step::If(_, _, to) | Step::Else(to) = step { Some(*to) } else { None }).collect();
    assert!(matches!(jumps[..], [other, end] if other < end && end < code.steps.len()));
    let mut open = counts();
    // 閉じる命令 (語 21 の一つ) を、何もしない戻りに変える。
    let at = open.iter().position(|word| *word == 0x15 | 1 << 24).unwrap();
    open[at] = 0x3E | 1 << 24;
    assert!(parse(Stage::Pixel, &open).is_none());
}

/// 標本しない試験の、標本の答え。
struct Seven;

impl Sampling for Seven {
    fn sample(&self, _view: usize, _sampler: usize, _at: &Register, _level: Level<'_>) -> Register {
        [[7; LANES]; 4]
    }
}

/// 一つの命令の列で、並びごとに違う回数の輪と枝を進める。
#[test]
fn a_shader_runs_every_lane() {
    let code = parse(Stage::Pixel, &counts()).unwrap();
    let mut machine = Machine::new(&code, &[]);
    let lane = |pick: fn(u32) -> u32| core::array::from_fn(|at| pick(u32::try_from(at).unwrap()));
    machine.inputs[0] = [lane(|at| at), lane(|at| at & 1), lane(|at| at & 2), NONE];
    machine.run(&Seven);
    assert_eq!(machine.outputs[0][0], lane(|at| if at & 2 == 0 { 9 } else { at }));
    assert_eq!(machine.outputs[0][1], lane(|at| if at & 2 == 0 { 9 } else { at * 2 }));
    assert_eq!(machine.kept.map(|kept| kept != 0), core::array::from_fn(|at| at & 1 == 0));
    let sampled = parse(Stage::Pixel, &words(0, &samples())).unwrap();
    let mut machine = Machine::new(&sampled, &[]);
    machine.run(&Seven);
    assert_eq!(machine.outputs[0], [[7; LANES]; 4]);
}

/// 2×1 と 1×1 の二段の、赤が 0・200 と 100 のテクスチャ。
fn ramp() -> (Texture, Vec<u8>) {
    let bytes = vec![0, 0, 0, 255, 200, 0, 0, 255, 100, 0, 0, 255];
    (Texture { memory: Contents::of(bytes.clone()), texels: Texels::Rgba, levels: vec![surface(2, 1), Slab { offset: 8, ..surface(1, 1) }] }, bytes)
}

/// 座標 `u` と段 `lod` の標本の赤。
fn red(sampler: &Sampler, u: f32, lod: f32) -> f32 {
    let (texture, bytes) = ramp();
    f32::from_bits(texture.sample(&bytes, sampler, &[[u.to_bits(); LANES], NONE, NONE, NONE], Level::Given(&[lod.to_bits(); LANES]))[0][0])
}

/// 横・縦・段の順に 1/256 の端数で混ぜる。
#[test]
fn texels_are_mixed_in_order() {
    let linear = Sampler { blends: [true; 3], reach: [Reach::Clamp; 2], bias: 0.0, range: [0.0, 9.0], border: [0.1, 0.0, 0.0, 1.0] };
    assert_eq!([(0.25, 0.0), (0.5, 0.0), (0.75, 0.0), (0.5, 1.0), (0.25, 0.5)].map(|(u, lod)| red(&linear, u, lod)), [0.0, 100.0 / 255.0, 200.0 / 255.0, 100.0 / 255.0, 50.0 / 255.0]);
    let point = Sampler { blends: [false, false, true], ..linear };
    assert_eq!(red(&point, 0.6, 0.5), {
        let (from, to) = (200.0f32 / 255.0, 100.0f32 / 255.0);
        from + (to - from) * 0.5
    });
    let place = |reach: Reach, u: f32| red(&Sampler { blends: [false; 3], reach: [reach; 2], ..linear }, u, 0.0) * 255.0;
    assert_eq!([Reach::Wrap, Reach::Mirror, Reach::Clamp, Reach::Once].map(|reach| place(reach, 1.25).round()), [0.0, 200.0, 200.0, 200.0]);
    assert_eq!([Reach::Wrap, Reach::Mirror, Reach::Clamp, Reach::Once].map(|reach| place(reach, -0.25).round()), [200.0, 0.0, 0.0, 0.0]);
    assert_eq!(place(Reach::Border, 1.25).round(), 26.0);
}

/// 選ぶ段は、取り方の範囲と段の数の中。
#[test]
fn levels_stay_in_the_range() {
    let nearest = Sampler { blends: [true, true, false], reach: [Reach::Clamp; 2], bias: 0.0, range: [0.0, 9.0], border: [0.0; 4] };
    let level = |sampler: &Sampler, lod: f32| red(sampler, 0.0, lod) * 255.0;
    assert_eq!([-5.0, 0.4, 0.5, 40.0].map(|lod| level(&nearest, lod).round()), [0.0, 0.0, 100.0, 100.0]);
    assert_eq!(level(&Sampler { range: [1.0, 1.0], ..nearest }, 0.0).round(), 100.0);
    assert_eq!(level(&Sampler { bias: 1.0, ..nearest }, 0.0).round(), 100.0);
}

/// 縮めたテクスチャは、テクセルの入る塊を行の幅で選び、塊の中の番号で色を選ぶ。
#[test]
fn packed_texels_are_read_from_their_blocks() {
    let nearest = Sampler { blends: [false; 3], reach: [Reach::Clamp; 2], bias: 0.0, range: [0.0, 9.0], border: [0.0; 4] };
    // 端の色が赤と青で、左上のテクセルだけが青の塊と、全て緑の塊。
    let (first, second) = ([0x00, 0xF8, 0x1F, 0x00, 1, 0, 0, 0], [0xE0, 0x07, 0, 0, 0, 0, 0, 0]);
    let read = |kind: Block, alphas: [Vec<u8>; 2]| {
        let [near, far] = alphas;
        let bytes = [near, first.to_vec(), far, second.to_vec()].concat();
        let level = Slab { offset: 0, row: bytes.len() / 2, width: 4, height: 8 };
        let texture = Texture { memory: Contents::of(bytes.clone()), texels: Texels::Packed(kind), levels: vec![level] };
        [(0, 0), (1, 0), (3, 7)].map(|(column, row): (u8, u8)| {
            let at = [(f32::from(column) + 0.5) / 4.0, (f32::from(row) + 0.5) / 8.0].map(f32::to_bits);
            let lanes = texture.sample(&bytes, &nearest, &[[at[0]; LANES], [at[1]; LANES], NONE, NONE], Level::Given(&[0; LANES]));
            lanes.map(|lane| f32::from_bits(lane[0]) * 255.0)
        })
    };
    assert_eq!(read(Block::Cut, [Vec::new(), Vec::new()]), [[0.0, 0.0, 255.0, 255.0], [255.0, 0.0, 0.0, 255.0], [0.0, 255.0, 0.0, 255.0]]);
    let listed = read(Block::Listed, [vec![0xF0, 0, 0, 0, 0, 0, 0, 0], vec![0, 0, 0, 0, 0, 0, 0, 0x30]]);
    assert_eq!(listed.map(|[_, _, _, alpha]| alpha.round()), [0.0, 255.0, 51.0]);
    let mixed = read(Block::Mixed, [vec![200, 100, 0b1000, 0, 0, 0, 0, 0], vec![7, 9, 0, 0, 0, 0, 0, 0]]);
    assert_eq!(mixed.map(|[_, _, _, alpha]| alpha.round()), [200.0, 100.0, 7.0]);
}

#[test]
fn a_moved_index_wraps_at_32_bits() {
    // 足し分 0xFFFF_FFFF は一つ前を指す。64 ビットのホストでも、配る Wasm と同じになる。
    assert_eq!(super::run::moved_to(2, u32::MAX), 1);
}

proptest! {
    /// 数えを使う口は、追記と取り出しの命令の口の順。
    #[test]
    fn counting_slots_follow_the_instructions(slots in proptest::collection::vec((any::<u32>(), any::<bool>()), 0..4)) {
        let mut code = parse(Stage::Compute, &TRIPLE).unwrap();
        let to = Write { place: Some(Place::Temp(0)), moved: None, mask: [true; PARTS], saturate: false };
        code.steps = slots.iter().map(|(slot, taking)| Step::Count(to, *slot, *taking)).collect();
        prop_assert_eq!(code.counting(), slots.iter().map(|(slot, _)| *slot).collect::<Vec<_>>());
    }
}

proptest! {
    /// 入力を宣言したシェーダーだけが頂点を読む。
    #[test]
    fn declared_inputs_are_fed(inputs in 0..4u32) {
        let mut ops: Vec<Vec<u32>> = (0..inputs).map(|at| op(95, &[&to(1, at, ALL)])).collect();
        ops.push(op(62, &[]));
        prop_assert_eq!(parse(Stage::Vertex, &words(1, &ops)).map(|code| code.fed()), Some(inputs != 0));
    }

    /// 塗り方を片付けても、中身のバイトと大きさは同じまま、たまった塗りが無くなる。
    #[test]
    fn settling_keeps_the_bytes(old in prop::collection::vec(any::<u8>(), 28), fills in prop::collection::vec((any::<u8>(), any::<bool>()), 0..5)) {
        let mut contents = fills.iter().fold(Contents::of(old), |under, (value, covers)| over(under, *covers, fill(*value)));
        let bytes = contents.bytes();
        contents.settle();
        prop_assert_eq!((contents.bytes(), contents.size(), contents.depth()), (bytes, 28, 0));
    }
}

proptest! {
    #[test]
    fn integer_halves_match_wide_arithmetic(a: u32, b: u32) {
        let unsigned = u128::from(a).wrapping_mul(u128::from(b)) >> 32;
        prop_assert_eq!(u128::from(unsigned_high(a, b)), unsigned & 0xFFFF_FFFF);
        let signed = i128::from(a.cast_signed()).wrapping_mul(i128::from(b.cast_signed())) >> 32;
        prop_assert_eq!(i128::from(signed_high(a, b).cast_signed()), signed);
    }
}
