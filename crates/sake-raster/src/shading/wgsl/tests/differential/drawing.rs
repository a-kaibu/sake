//! 描く命令を丸ごと、CPU の `Draw::paint` と GPU で比べる。

use crate::shading::bias::{Bias, Step as Unit};
use std::rc::Rc;

use proptest::prelude::*;
use proptest::strategy::ValueTree;
use proptest::test_runner::TestRunner;

use super::super::super::super::contents::{Contents, Painter};
use super::super::super::super::mesh::{Cull, FillMode, Shape, Viewport};
use super::super::super::super::output::Depths;
use super::super::super::super::paint::{Coloring, Draw, Element, Field, Pixels, Program, Slab, Stream};
use super::super::super::super::program::{Binary, Lod, Place, Recipe, Sample, Stage, Step, System, Unary};
use super::super::super::super::texture::Texture;
use super::super::super::bindings::{Bindings, Viewed};
use super::super::super::draw::module;
use super::{depths, merges, register, sheets, tests, to, words};

/// 画素シェーダーの形の数。
const SHADERS: usize = 6;

/// 頂点シェーダー: 位置と値を写す。
fn vertex() -> Recipe {
    let all = [true; 4];
    let copied = |at| Step::One(Unary::Move, to(Place::Output(at), all), register(Place::Input(at), [0, 1, 2, 3]));
    Recipe { outputs: 2, declared: 3, position: Some(0), ..recipe(Stage::Vertex, vec![copied(0), copied(1), Step::Return]) }
}

/// 何も読まないシェーダー。
fn recipe(stage: Stage, steps: Vec<Step>) -> Recipe {
    Recipe {
        stage, steps, temps: 2, arrays: Vec::new(), inputs: 3, outputs: 1, declared: 1, reads: Vec::new(), holds: Vec::new(), systems: Vec::new(), position: None,
        table: Vec::new(), buffers: Vec::new(), pickers: Vec::new(), views: Vec::new(), forms: Vec::new(), depth: false, discards: false, group: [0; 3], stores: Vec::new(), bindings: Vec::new(), shared: Vec::new(),
    }
}

/// 形の番号 `shader` の画素シェーダー。値は入力 1、画素の位置は入力 2。
fn pixel(shader: usize) -> Recipe {
    let (all, same) = ([true; 4], [0, 1, 2, 3]);
    let value = register(Place::Input(1), same);
    let out = to(Place::Output(0), all);
    let copy = Step::One(Unary::Move, out, value);
    let steps = match shader {
        1 => vec![Step::Two(Binary::Mul, out, value, register(Place::Input(2), [3, 2, 3, 2]))],
        2 => vec![Step::Two(Binary::Less, to(Place::Temp(0), all), value, register(Place::Input(1), [1, 2, 3, 0])), Step::Discard(true, register(Place::Temp(0), [0; 4])), copy],
        3 => vec![Step::One(Unary::Move, to(Place::Depth, [true, false, false, false]), register(Place::Input(1), [2; 4])), copy],
        4 => vec![Step::Sample(Sample { form: crate::shading::program::Form::Plane, to: out, at: value, view: 0, parts: same, sampler: 0, lod: Lod::Slopes, reference: None, moved: [0; 3] })],
        // 形 0 と 5 は写すだけ。
        _ => vec![copy],
    };
    let mut steps = steps;
    steps.push(Step::Return);
    // 最後の形は、後の二つの要素を補間しない。
    let (reads, holds) = if shader == 5 { (vec![(1, 0), (1, 1)], vec![(1, 2), (1, 3)]) } else { (same.map(|part| (1, part)).to_vec(), Vec::new()) };
    Recipe { reads, holds, systems: vec![(2, System::Position)], depth: shader == 3, discards: shader == 2, ..recipe(Stage::Pixel, steps) }
}

/// 一つの頂点の位置と値。
fn corner() -> impl Strategy<Value = [f32; 8]> {
    let across = || prop_oneof![(-12i8..=12).prop_map(|step| f32::from(step) / 8.0), -1.5f32..1.5];
    let w = prop_oneof![3 => Just(1.0f32), 1 => 0.25f32..3.0];
    let value = || prop_oneof![(0u8..=8).prop_map(|step| f32::from(step) / 8.0), -0.25f32..1.25];
    (across(), across(), -0.2f32..1.2, w, [value(), value(), value(), value()]).prop_map(|(x, y, z, w, [a, b, c, d])| [x * w, y * w, z * w, w, a, b, c, d])
}

fn pick<T: Strategy>(runner: &mut TestRunner, strategy: T) -> T::Value {
    strategy.new_tree(runner).unwrap().current()
}

/// 面の形の語を、GPU の並びにする。
fn packed(bytes: &[u8]) -> Vec<u32> {
    bytes.chunks(4).map(|chunk| u32::from_le_bytes(core::array::from_fn(|at| chunk.get(at).copied().unwrap_or_default()))).collect()
}

/// `at` 番目の描く命令の並び。
pub(super) fn drawn(runner: &mut TestRunner, at: usize) -> String {
    let shader = at % SHADERS;
    let code = Rc::new(pixel(shader));
    let (width, height) = pick(runner, (1u16..20, 1u16..20));
    let corners = pick(runner, proptest::collection::vec(corner(), 6));
    let indices = pick(runner, proptest::collection::vec(0u32..6, 3..13));
    let bytes: Vec<u8> = corners.iter().flatten().flat_map(|part| part.to_le_bytes()).collect();
    let (pixels, size) = pick(runner, proptest::sample::select(vec![(Pixels::Rgba, 4usize), (Pixels::Bgra, 4), (Pixels::Singles, 16), (Pixels::Single, 4), (Pixels::Halves, 8), (Pixels::Uints, 4)]));
    let surface = Slab { offset: 0, row: usize::from(width).saturating_mul(size), width, height };
    let (cull, counter, clips) = pick(runner, (proptest::sample::select(vec![Cull::None, Cull::Clockwise, Cull::Counter]), any::<bool>(), any::<bool>()));
    let deep = pick(runner, proptest::option::of((tests(), any::<bool>()))).map(|(test, short)| {
        let test = if short { super::Test { stencil: None, depths: Depths::Short, ..test } } else { test };
        let size = match test.depths {
            Depths::Single => 8,
            Depths::Short => 2,
            Depths::Plain | Depths::Packed => 4,
        };
        (Slab { offset: 0, row: usize::from(width).saturating_mul(size), width, height }, test)
    });
    let from = pick(runner, sheets());
    let (textures, samplers) = if shader == 4 {
        (vec![(0, Texture { memory: Contents::of(from.bytes.clone()), ..from.texture.clone() })], vec![(0, from.sampler)])
    } else {
        (Vec::new(), Vec::new())
    };
    let [left, top, right, bottom] = pick(runner, [0u16..4, 0u16..4, 8u16..24, 8u16..24]);
    // 塗ってよい範囲は面の中 (`sake-d3d11-core` の `bounds`)。
    let bounds = pick(runner, prop_oneof![Just([0..width, 0..height]), Just([left.min(width)..right.min(width), top.min(height)..bottom.min(height)])]);
    let (corner_x, corner_y) = pick(runner, (-4i8..4, -4i8..4));
    let depth_range = pick(runner, prop_oneof![Just([0.0f32, 1.0]), Just([0.25, 0.75]), Just([1.0, 0.0])]);
    let mut merge = pick(runner, merges());
    // 浮動小数の描く先へ混ぜる描画は GPU に渡さない。
    if pixels.real().is_some() {
        merge.mixes = None;
    }
    let draw = Draw {
        vertex: Program::new(Rc::new(vertex()), Vec::new()),
        pixel: Program::new(Rc::clone(&code), Vec::new()),
        textures,
        samplers,
        vertex_textures: Vec::new(),
        alpha_coverage: false,
        vertex_samplers: Vec::new(),
        elements: vec![
            Element { register: 0, stream: 0, offset: 0, field: Field::Singles(4) },
            Element { register: 1, stream: 0, offset: 16, field: Field::Singles(4) },
        ],
        streams: vec![Stream { bytes, stride: 32 }],
        indices,
        view: Viewport { corner: [f32::from(corner_x), f32::from(corner_y)], size: [f32::from(width), f32::from(height)], depths: depth_range },
        bounds,
        cull,
        shape: Shape::Triangles(FillMode::Solid),
        counter,
        clips,
        bias: pick(runner, prop_oneof![Just(Bias::default()), Just(Bias { units: 1000, clamp: 0.0, slope: 1.5, step: Unit::Floating })]),
        colors: vec![Coloring { register: 0, plane: 0, surface, pixels, merge }],
        deep,
        numbering: crate::shading::paint::Numbering::default(),
    };
    let length = usize::from(width).saturating_mul(usize::from(height));
    let noise = pick(runner, proptest::collection::vec(words(), length.saturating_mul(size / 4)));
    let mut color: Vec<u8> = noise.iter().flat_map(|word| word.to_le_bytes()).collect();
    let short = draw.deep.is_some_and(|(_, test)| test.depths == Depths::Short);
    let mut deep: Vec<u8> = match &draw.deep {
        None => Vec::new(),
        Some(_) if short => pick(runner, proptest::collection::vec(proptest::sample::select(vec![0u16, 0x4000, 0x8000, 0xFFFF]), length)).iter().flat_map(|word| word.to_le_bytes()).collect(),
        Some(_) => pick(runner, proptest::collection::vec((depths(), any::<u32>()), length)).iter().flat_map(|(depth, rest)| [depth.to_le_bytes(), rest.to_le_bytes()]).flatten().collect(),
    };
    let spread = |bytes: &[u8]| -> Vec<u32> {
        if short { bytes.chunks(2).map(|pair| u32::from(u16::from_le_bytes([pair[0], pair[1]]))).collect() } else { packed(bytes) }
    };
    let (color_before, deep_before) = (packed(&color), spread(&deep));
    let work = draw.work().unwrap();
    draw.paint(&mut Painter::default(), core::slice::from_mut(&mut color), &mut deep);
    let textured = draw.textures.first().map(|(_, texture)| Bindings::new(&[Viewed { slot: 0, texture, bytes: &from.bytes }], &[(0, from.sampler)]));
    let textured = textured.map_or_else(String::new, |bound| format!(",\"texels\":{:?},\"tables\":{:?}", bound.texels, bound.tables));
    let floats = matches!(pixels, Pixels::Singles | Pixels::Single);
    let mut want = packed(&color);
    want.extend(spread(&deep));
    let steps = format!("{shader} {pixels:?} {width}x{height} {:?}", draw.colors.first().map(|color| &color.merge));
    format!(
        "{{\"code\":{:?},\"steps\":{steps:?},\"frame\":{:?},\"groups\":{},\"color\":{color_before:?},\"deep\":{deep_before:?},\"floats\":{floats},\"want\":{want:?}{textured}}}",
        module(&code), work.frame, work.groups
    )
}
