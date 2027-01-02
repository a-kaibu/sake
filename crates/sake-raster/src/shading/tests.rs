//! 命令の語から塗った画素までを通す試験。

mod shaders;

use std::rc::Rc;

use proptest::prelude::*;

use super::compute::{Bank, Window, group};
use super::contents::Contents;
use super::mesh::{Cull, FillMode, Shape, Viewport};
use super::output::{Compare, Depths, Merge, Test};
use super::paint::{Action, Coloring, Draw, Element, Field, Fill, Picture, Pixels, Program, Stream, Slab};
use super::program::reader::parse;
use super::program::{PARTS, Place, Recipe, Stage, Step, Write};
use super::run::{LANES, Level, Machine, NONE, Register, Sampling, signed_high, unsigned_high, field_mask};
use super::texture::{Reach, Reduction, Sampler, Octets, Stack, Surfaces, Texels, Texture};
use crate::fixed3d::Block;
use sake_geom::Size;
mod compute;
mod wave;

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
pub(super) fn passes() -> Recipe {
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
        samplers: vec![(0, Sampler { reduction: Reduction::Weighted, blends: [false; 3], reach: [Reach::Clamp; 3], bias: 0.0, range: [0.0, 9.0], border: [0.0; 4], anisotropy: 1 })],
        vertex_textures: Vec::new(),
        alpha_coverage: false,
        vertex_samplers: Vec::new(),
        elements: vec![Element { register: 0, stream: 0, offset: 0, field: Field::Singles(2) }, Element { register: 1, stream: 0, offset: 8, field: Field::Singles(2) }],
        streams: vec![Stream { bytes, stride: 16 }],
        indices: vec![0, 1, 2, 2, 1, 3],
        view: Viewport { corner: [0.0; 2], size: [f32::from(width), f32::from(height)], depths: [0.0, 1.0] },
        bounds: [0..width, 0..height],
        cull: Cull::None,
        shape: Shape::Triangles(FillMode::Solid),
        counter: false,
        clips: true, bias: crate::shading::bias::Bias::default(),
        colors: vec![Coloring { register: 0, plane: 0, surface: surface(width, height), pixels: Pixels::Rgba, merge: Merge { mixes: None, factor: [0.0; 4], mask: [true; 4], logic: None } }],
        deep: None,
        numbering: crate::shading::paint::Numbering::default(),
    }
}

/// 一つの描く先への命令を溜めた中身。
fn over(target: Contents, covers: bool, action: Action) -> Contents {
    Contents::painted(smallvec::smallvec![target], &[covers], action).remove(0)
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
    assert!(!half.covers(0));
    let source = over(Contents::of(vec![7; 32]), false, Action::Draw(Rc::new(half)));
    let expected = [vec![7; 4], [255, 0, 51, 255].repeat(3), vec![7; 16]].concat();
    let texture = Texture { memory: source, texels: Texels::Octets(Octets::Rgba), surfaces: Surfaces::Layers(vec![vec![surface(4, 2)]]), truncates: false, line: false };
    let copy = Rc::new(square(parse(Stage::Pixel, &words(0, &samples())).unwrap(), vec![(0, texture)], Vec::new(), [4, 2]));
    assert!(copy.covers(0));
    let made = over(Contents::of(vec![0; 32]), copy.covers(0), Action::Draw(Rc::clone(&copy)));
    assert_eq!((made.depth(), &made.bytes()[..]), (2, &expected[..]));
    // 深さの試しで落ちる画素は塗らず、深さも変えない。
    let mut hidden = Rc::try_unwrap(copy).unwrap_or_else(|_| square(passes(), Vec::new(), Vec::new(), [4, 2]));
    hidden.deep = Some((Slab { row: 32, ..surface(4, 2) }, Test { depths: Depths::Single, depth: Some((Compare::Greater, true)), stencil: None }));
    assert!(!hidden.covers(0));
    let targets = Contents::painted(smallvec::smallvec![Contents::of(vec![3; 32]), Contents::of(vec![0; 64])], &[false; 2], Action::Draw(Rc::new(hidden)));
    assert!(targets[0].bytes().iter().all(|byte| *byte == 3) && targets[1].bytes().iter().all(|byte| *byte == 0));
}

proptest! {
    #[test]
    fn chains_are_sampled_by_their_levels(first in any::<u8>(), second in any::<u8>()) {
        let sampler = Sampler { reduction: Reduction::Weighted, blends: [false, false, true], reach: [Reach::Wrap; 3], bias: 0.0, range: [0.0, f32::MAX], border: [0.0; 4], anisotropy: 1 };
        let picture = Picture::chain(vec![(vec![first; 16], Size { width: 2, height: 2 }), (vec![second; 4], Size { width: 1, height: 1 })], sampler);
        let value = |byte: u8| [f32::from(byte) / 255.0; 4];
        // 差が無ければ初めの段、二つ分の差なら二つ目の段。
        prop_assert_eq!(picture.sample([0.25, 0.25], [[0.0; 2]; 2]), value(first));
        prop_assert_eq!(picture.sample([0.25, 0.25], [[1.0, 0.0], [0.0, 0.0]]), value(second));
    }

    #[test]
    fn stages_carry_values_from_vertex_to_pixel(vertices in proptest::collection::vec(([-4.0f32..4.0, -4.0f32..4.0, -4.0f32..4.0, 1.0f32..4.0], [0.0f32..1.0, 0.0f32..1.0, 0.0f32..1.0, 0.0f32..1.0]), 0..40)) {
        // 1 番の入力の値を、そのまま色にする。
        let pixel = parse(Stage::Pixel, &words(0, &[op(0x62 | 2 << 11, &[&to(1, 1, ALL)]), op(101, &[&to(2, 0, ALL)]), op(54, &[&to(2, 0, ALL), &from(1, 1, SAME)]), op(62, &[])])).unwrap();
        let vertex = passes();
        let linkage = super::paint::Linkage { vertex: &vertex, pixel: &pixel, constants: &[], pictures: &[] };
        let inputs: Vec<_> = vertices.iter().map(|(position, color)| vec![*position, *color]).collect();
        let shaded = linkage.vertices(&inputs);
        prop_assert!(shaded.iter().map(|made| made.position).eq(vertices.iter().map(|(position, _)| *position)));
        let values: Vec<_> = shaded.into_iter().map(|made| made.varyings).collect();
        // 組に並べても、画素ごとの色は組の中の順のまま。
        let grouped: Vec<[Vec<f32>; 4]> = values.as_chunks::<4>().0.to_vec();
        let quads = linkage.quads(&grouped);
        let whole = values.as_chunks::<4>().0.len().saturating_mul(4);
        prop_assert!(quads.into_iter().flatten().eq(vertices.iter().take(whole).map(|(_, color)| Some(*color))));
        let colors = linkage.pixels(&values);
        prop_assert!(colors.into_iter().eq(vertices.iter().map(|(_, color)| Some(*color))));
    }
}

proptest! {
    /// 読む枚は、座標を偶数丸めした番号を枚の中に止めたもの。
    #[test]
    fn a_layer_is_rounded_to_even_and_kept_inside(count in 1usize..6, step in -40i16..40) {
        let layers: Vec<Vec<Slab>> = (0..count).map(|at| vec![Slab { offset: at, row: 4, width: 1, height: 1 }]).collect();
        let flat = Surfaces::Layers(layers.clone());
        prop_assert_eq!((flat.first().map(|slab| slab.offset), flat.count(), flat.depth()), (Some(0), 1, None));
        let deep = Surfaces::Volume(layers);
        prop_assert_eq!((deep.first().map(|slab| slab.offset), deep.count(), deep.depth()), (Some(0), count, Some(1)));
        let at = f32::from(step) / 4.0;
        let (Stack::Flat(levels), _) = flat.spot([0.0, 0.0, at]) else { return Err(TestCaseError::fail("2D は一枚の段の並び")) };
        let found = levels.first().map(|slab| slab.offset);
        // 四分の一ずつの座標の偶数丸め。
        let (whole, rest) = (step.div_euclid(4), step.rem_euclid(4));
        let even = whole.saturating_add(i16::from(rest == 3 || (rest == 2 && whole.rem_euclid(2) == 1)));
        let expected = usize::try_from(even.max(0)).unwrap_or(0).min(count.saturating_sub(1));
        prop_assert_eq!(found, Some(expected));
    }
}
