//! シェーダーの語の読み方と、並びの実行の試験。

use super::*;
use crate::shading::program::{Binary, Lod, Place, Read, Sample, Step, Unary, Value, Write, PARTS};
use crate::shading::run::Lane;

/// 語を読んだシェーダーの宣言と、受けない語。
#[test]
fn the_used_shaders_are_read() {
    let good = words(0, &samples());
    let code = parse(Stage::Pixel, &good).unwrap();
    assert_eq!((code.views(), code.samplers(), code.constants().len(), code.steps.len()), (&[0][..], &[0][..], 0, 2));
    assert_eq!(code.reads, [(1, 0), (1, 1)]);
    // 模型 5.0 は受け、5.1 は受けない。
    let mut version = good.clone();
    version[0] = 0x50;
    assert!(parse(Stage::Pixel, &version).is_some());
    version[0] = 0x51;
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
    fn sample(&self, _view: usize, _sampler: usize, _at: &Register, _level: Level<'_>, _reference: Option<&Lane>, _moved: [i32; 3]) -> Register {
        [[7; LANES]; 4]
    }

    fn gather(&self, _view: usize, _sampler: usize, _at: &Register, _pick: &crate::shading::run::Pick) -> Register {
        [[7; LANES]; 4]
    }

    fn extent(&self, _view: usize, _level: u32) -> crate::shading::sizes::Extent {
        crate::shading::sizes::Extent { size: Some([7; 3]), layers: 7, levels: 7 }
    }

    fn texel(&self, _view: usize, _at: &Register) -> Register {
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
    (Texture { memory: Contents::of(bytes.clone()), texels: Texels::Octets(Octets::Rgba), surfaces: Surfaces::Layers(vec![vec![surface(2, 1), Slab { offset: 8, ..surface(1, 1) }]]), truncates: false, line: false }, bytes)
}

/// 座標 `u` と段 `lod` の標本の赤。
fn red(sampler: &Sampler, u: f32, lod: f32) -> f32 {
    let (texture, bytes) = ramp();
    f32::from_bits(texture.sample(&bytes, sampler, &[[u.to_bits(); LANES], NONE, NONE, NONE], Level::Given(&[lod.to_bits(); LANES]), None, [0; 3])[0][0])
}

/// 横・縦・段の順に 1/256 の端数で混ぜる。
#[test]
fn texels_are_mixed_in_order() {
    let linear = Sampler { reduction: Reduction::Weighted, blends: [true; 3], reach: [Reach::Clamp; 3], bias: 0.0, range: [0.0, 9.0], border: [0.1, 0.0, 0.0, 1.0], anisotropy: 1 };
    assert_eq!([(0.25, 0.0), (0.5, 0.0), (0.75, 0.0), (0.5, 1.0), (0.25, 0.5)].map(|(u, lod)| red(&linear, u, lod)), [0.0, 100.0 / 255.0, 200.0 / 255.0, 100.0 / 255.0, 50.0 / 255.0]);
    let point = Sampler { reduction: Reduction::Weighted, blends: [false, false, true], ..linear };
    assert_eq!(red(&point, 0.6, 0.5), {
        let (from, to) = (200.0f32 / 255.0, 100.0f32 / 255.0);
        from + (to - from) * 0.5
    });
    let place = |reach: Reach, u: f32| red(&Sampler { reduction: Reduction::Weighted, blends: [false; 3], reach: [reach; 3], ..linear }, u, 0.0) * 255.0;
    assert_eq!([Reach::Wrap, Reach::Mirror, Reach::Clamp, Reach::Once].map(|reach| place(reach, 1.25).round()), [0.0, 200.0, 200.0, 200.0]);
    assert_eq!([Reach::Wrap, Reach::Mirror, Reach::Clamp, Reach::Once].map(|reach| place(reach, -0.25).round()), [200.0, 0.0, 0.0, 0.0]);
    assert_eq!(place(Reach::Border, 1.25).round(), 26.0);
}

/// 選ぶ段は、取り方の範囲と段の数の中。
#[test]
fn levels_stay_in_the_range() {
    let nearest = Sampler { reduction: Reduction::Weighted, blends: [true, true, false], reach: [Reach::Clamp; 3], bias: 0.0, range: [0.0, 9.0], border: [0.0; 4], anisotropy: 1 };
    let level = |sampler: &Sampler, lod: f32| red(sampler, 0.0, lod) * 255.0;
    assert_eq!([-5.0, 0.4, 0.5, 40.0].map(|lod| level(&nearest, lod).round()), [0.0, 0.0, 100.0, 100.0]);
    assert_eq!(level(&Sampler { range: [1.0, 1.0], ..nearest }, 0.0).round(), 100.0);
    assert_eq!(level(&Sampler { bias: 1.0, ..nearest }, 0.0).round(), 100.0);
}

/// 縮めたテクスチャは、テクセルの入る塊を行の幅で選び、塊の中の番号で色を選ぶ。
#[test]
fn packed_texels_are_read_from_their_blocks() {
    let nearest = Sampler { reduction: Reduction::Weighted, blends: [false; 3], reach: [Reach::Clamp; 3], bias: 0.0, range: [0.0, 9.0], border: [0.0; 4], anisotropy: 1 };
    // 端の色が赤と青で、左上のテクセルだけが青の塊と、全て緑の塊。
    let (first, second) = ([0x00, 0xF8, 0x1F, 0x00, 1, 0, 0, 0], [0xE0, 0x07, 0, 0, 0, 0, 0, 0]);
    let read = |kind: Block, alphas: [Vec<u8>; 2]| {
        let [near, far] = alphas;
        let bytes = [near, first.to_vec(), far, second.to_vec()].concat();
        let level = Slab { offset: 0, row: bytes.len() / 2, width: 4, height: 8 };
        let texture = Texture { memory: Contents::of(bytes.clone()), texels: Texels::Packed(kind), surfaces: Surfaces::Layers(vec![vec![level]]), truncates: false, line: false };
        [(0, 0), (1, 0), (3, 7)].map(|(column, row): (u8, u8)| {
            let at = [(f32::from(column) + 0.5) / 4.0, (f32::from(row) + 0.5) / 8.0].map(f32::to_bits);
            let lanes = texture.sample(&bytes, &nearest, &[[at[0]; LANES], [at[1]; LANES], NONE, NONE], Level::Given(&[0; LANES]), None, [0; 3]);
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
    assert_eq!(super::super::run::moved_to(2, u32::MAX), 1);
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

    #[test]
    fn a_field_mask_covers_its_bits(width: u32, offset: u32) {
        let (low, high) = (offset & 31, (offset & 31).saturating_add(width & 31));
        let bits = (0..32_u32).filter(|at| (low..high).contains(at)).fold(0_u32, |made, at| made | 1_u32.wrapping_shl(at));
        prop_assert_eq!(field_mask(width | 32, offset | 64), bits);
    }
}

/// 標本の結果をそのまま出力に書くシェーダーは真。出力に計算の結果を書くか、分岐があれば偽。
#[test]
fn a_shader_that_only_samples_passes_through() {
    let all = [true; PARTS];
    let to = |place| Write { place: Some(place), moved: None, mask: all, saturate: false };
    let read = |place| Read { value: Value::Register { place, moved: None, parts: [2, 1, 0, 3] }, absolute: false, negative: false };
    let literal = |value: f32| Read { value: Value::Literal([value.to_bits(); PARTS]), absolute: false, negative: false };
    let sample = |place| Step::Sample(Sample { form: crate::shading::program::Form::Plane, to: to(place), at: read(Place::Input(0)), view: 0, parts: [0, 1, 2, 3], sampler: 0, lod: Lod::Slopes, reference: None, moved: [0; 3] });
    let passes = |steps: Vec<Step>| {
        let mut code = Recipe::nothing(Stage::Pixel);
        code.steps = steps;
        code.passes_through()
    };
    let (out, temp) = (Place::Output(0), Place::Temp(0));
    let moved = |to_place, from| Step::One(Unary::Move, to(to_place), from);
    assert!(passes(vec![sample(out), Step::Return]));
    assert!(passes(vec![sample(out), moved(out, literal(1.0)), Step::Return]));
    assert!(passes(vec![sample(temp), moved(out, read(temp)), Step::Return]));
    assert!(passes(vec![moved(temp, read(Place::Input(0))), sample(temp), moved(out, read(temp))]));
    for refused in [
        vec![Step::Return],
        vec![moved(out, literal(1.0))],
        vec![sample(temp), moved(out, literal(0.0))],
        vec![sample(out), moved(out, literal(0.5))],
        vec![sample(out), moved(out, read(Place::Input(0)))],
        vec![sample(temp), moved(temp, read(Place::Input(0))), moved(out, read(temp))],
        vec![sample(temp), Step::Two(Binary::Mul, to(out), read(temp), literal(1.0))],
        vec![sample(out), Step::EndIf],
    ] {
        assert!(!passes(refused.clone()), "{refused:?}");
    }
}

proptest::proptest! {
    /// 座標の計算と標本の並びは、並べ方によらず、出力への標本があるときだけ真。出力への計算が一つでも混じれば偽。
    #[test]
    fn arithmetic_into_an_output_never_passes_through(kinds in proptest::collection::vec(0_usize..3, 0..8), at in 0_usize..9) {
        let to = |place| Write { place: Some(place), moved: None, mask: [true; PARTS], saturate: false };
        let read = Read { value: Value::Register { place: Place::Input(0), moved: None, parts: [0, 1, 2, 3] }, absolute: false, negative: false };
        let mut code = Recipe::nothing(Stage::Pixel);
        code.steps = kinds.iter().map(|kind| match kind {
            0 => Step::Sample(Sample { form: crate::shading::program::Form::Plane, to: to(Place::Output(0)), at: read, view: 0, parts: [0, 1, 2, 3], sampler: 0, lod: Lod::Slopes, reference: None, moved: [0; 3] }),
            1 => Step::Sample(Sample { form: crate::shading::program::Form::Plane, to: to(Place::Temp(1)), at: read, view: 0, parts: [0, 1, 2, 3], sampler: 0, lod: Lod::Slopes, reference: None, moved: [0; 3] }),
            _ => Step::Two(Binary::Mul, to(Place::Temp(0)), read, read),
        }).collect();
        proptest::prop_assert_eq!(code.passes_through(), kinds.contains(&0));
        code.steps.insert(at.min(code.steps.len()), Step::Two(Binary::Mul, to(Place::Output(0)), read, read));
        proptest::prop_assert!(!code.passes_through());
    }
}
