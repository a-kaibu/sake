//! 装置の状態の関数の性質。比べる相手は、渡した値と、ゲストに書かれたバイト。

use proptest::prelude::*;
use sake_winapi::args::{Bool32, ComObject, DataLength, Index, Number, StateBlockNumber, ValueType};
use sake_winapi::guest::Va;

use super::early as early_calls;
use super::{blocks, clip, matrices, shading, state};
use crate::scene::{Light, Material, calls};
use crate::view::MaterialVersion;
use crate::borrow::bench::{DATA, KEY, OUT, SIZE, THIS, memory, run, surface, table, word};
use crate::codes::{D3DERR_INBEGINSTATEBLOCK, D3DERR_INVALIDSTATEBLOCK, D3DERR_NOTINBEGINSTATEBLOCK, DD_OK, DDERR_ALREADYINITIALIZED, E_INVALIDARG};
use crate::devices::{Edition, Rasterizer};
use crate::faces::{Known, SurfaceVersion};
use crate::held::{Device7, Early};
use crate::objects::{Kind, Object, Table};
use crate::planes::Owner;

/// 描画先の面の番地。
const TARGET: u32 = 0x41;
/// Direct3D の番地。
const DIRECT3D: u32 = 0x42;

/// 版 1 の装置だけが持つ状態 (何も据えていない)。
pub(crate) fn early() -> Early {
    Early { edition: Edition::First { counts: THIS.0 }, faces: Known::default(), light_states: [0; 9], later: [0; 120], viewports: Vec::new(), current: None, seconds: Vec::new(), batch: None, texels: crate::texels::Texels::default(), counts: crate::tracking::Counts::default(), tracked: (false, false), matrices: crate::matrices::Matrices::default(), executed: crate::tracking::Executed::default(), picked: Vec::new(), bound: [0; 3] }
}

/// 番地 [`THIS`] に `rasterizer` の装置を持ち、4×2 の描画先がある表。
pub(crate) fn devices(rasterizer: Rasterizer, first: bool) -> Table {
    let device = Device7 { rasterizer, owner: Owner::borrowed(0), d3d: DIRECT3D, surface: TARGET, vertex_buffer: None, states: [0; 256], in_scene: false, viewport: [0; 6], transforms: [[0; 16]; 7], textures: Vec::new(), texstates: Vec::new(), material: [0; 17], lights: Vec::new(), recording: None, state_blocks: Vec::new(), clip_status: (0, [0; 4]), clip_planes: Vec::new(), early: first.then(early) };
    let mut held = table(Kind::Device7(Box::new(device)));
    held.objects.insert(TARGET, Object { refs: 1, kind: Kind::Surface(Box::new(surface(0, SurfaceVersion::Seventh))), serial: 1 });
    held.objects.insert(DIRECT3D, Object { refs: 1, kind: Kind::Direct3d { owner: THIS.0, version: crate::faces::Direct3dVersion::Seventh }, serial: 2 });
    held
}

/// `words` を `at` に置く。
fn place(memory: &mut sake_ordered::BTreeMap<u32, u8>, at: Va, words: &[u32]) {
    let bytes: Vec<u8> = words.iter().flat_map(|word| word.to_le_bytes()).collect();
    crate::borrow::bench::poke(memory, at, &bytes);
}

/// 測っていない仕組み。
fn rasterizers() -> impl Strategy<Value = Rasterizer> {
    prop_oneof![Just(Rasterizer::Rgb), Just(Rasterizer::Mmx), Just(Rasterizer::Hal), Just(Rasterizer::Tnl), Just(Rasterizer::Ramp)]
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(300))]

    #[test]
    fn ddraw_device_lookups_follow_the_rasterizer(rasterizer in rasterizers(), first in any::<bool>()) {
        let mut held = devices(rasterizer, first);
        let software = rasterizer.draws_in_software();
        let measured = matches!(rasterizer, Rasterizer::Rgb | Rasterizer::Mmx | Rasterizer::Hal);
        prop_assert!(held.any_device7(THIS.0).is_ok());
        prop_assert!(held.any_device7_mut(THIS.0).is_ok());
        prop_assert_eq!(held.device7(THIS.0).is_ok(), software);
        prop_assert_eq!(held.device7_mut(THIS.0).is_ok(), software);
        prop_assert_eq!(held.measured7(THIS.0).is_ok(), measured);
        prop_assert_eq!(held.early_mut(THIS.0).is_ok(), first);
        prop_assert!(held.any_device7(TARGET).is_err());
    }

    #[test]
    fn ddraw_viewports_and_transforms_come_back(values in any::<[u32; 6]>(), matrix in any::<[u32; 16]>(), kind in 0..9_u32) {
        let (mut held, mut memory) = (devices(Rasterizer::Rgb, false), memory());
        place(&mut memory, DATA, &values);
        let set = run(&mut held, &mut memory, |s| state::set_viewport(s, (THIS, DATA))).unwrap();
        let [x, y, width, height, ..] = values;
        let fits = x.checked_add(width).is_some_and(|right| right <= 4) && y.checked_add(height).is_some_and(|bottom| bottom <= 2);
        prop_assert_eq!(set.value, if fits { DD_OK } else { E_INVALIDARG });
        run(&mut held, &mut memory, |s| state::get_viewport(s, (THIS, OUT))).unwrap();
        prop_assert_eq!(word(&mut memory, OUT), if fits { x } else { 0 });
        place(&mut memory, KEY, &matrix);
        run(&mut held, &mut memory, |s| state::set_transform(s, (THIS, ValueType(kind), KEY))).unwrap();
        let got = run(&mut held, &mut memory, |s| state::get_transform(s, (THIS, ValueType(kind), OUT))).unwrap();
        let known = (1..=6).contains(&kind);
        prop_assert_eq!(got.value, if known { DD_OK } else { E_INVALIDARG });
        if known {
            prop_assert_eq!(word(&mut memory, OUT), matrix[0]);
        }
        let product = run(&mut held, &mut memory, |s| state::multiply_transform(s, (THIS, ValueType(kind), KEY))).unwrap();
        prop_assert_eq!(product.value, if known { DD_OK } else { E_INVALIDARG });
        prop_assert!(run(&mut held, &mut memory, |s| state::multiply_transform(s, (THIS, ValueType(kind), Va::new(0)))).is_err());
    }

    #[test]
    fn ddraw_render_states_and_blocks_record(value in any::<u32>(), block in 0..6_u32) {
        let (mut held, mut memory) = (devices(Rasterizer::Rgb, false), memory());
        let zenable = ValueType(7);
        let read = |held: &mut Table, memory: &mut _| {
            run(held, memory, |s| state::get_render_state(s, (THIS, zenable, OUT))).unwrap();
            word(memory, OUT)
        };
        run(&mut held, &mut memory, |s| state::set_render_state(s, (THIS, zenable, Number(value)))).unwrap();
        prop_assert_eq!(read(&mut held, &mut memory), value);
        let large = run(&mut held, &mut memory, |s| state::set_render_state(s, (THIS, ValueType(999), Number(value)))).unwrap();
        prop_assert_eq!(large.value, DD_OK);
        prop_assert_eq!(run(&mut held, &mut memory, |s| state::get_render_state(s, (THIS, ValueType(999), OUT))).unwrap().value, E_INVALIDARG);
        prop_assert_eq!(run(&mut held, &mut memory, |s| blocks::end_state_block(s, (THIS, DATA))).unwrap().value, D3DERR_NOTINBEGINSTATEBLOCK);
        run(&mut held, &mut memory, |s| blocks::begin_state_block(s, (THIS,))).unwrap();
        prop_assert_eq!(run(&mut held, &mut memory, |s| blocks::begin_state_block(s, (THIS,))).unwrap().value, D3DERR_INBEGINSTATEBLOCK);
        run(&mut held, &mut memory, |s| state::set_render_state(s, (THIS, zenable, Number(!value)))).unwrap();
        prop_assert_eq!(read(&mut held, &mut memory), value);
        run(&mut held, &mut memory, |s| blocks::end_state_block(s, (THIS, DATA))).unwrap();
        let token = StateBlockNumber(word(&mut memory, DATA));
        run(&mut held, &mut memory, |s| blocks::apply_state_block(s, (THIS, token))).unwrap();
        prop_assert_eq!(read(&mut held, &mut memory), !value);
        run(&mut held, &mut memory, |s| state::set_render_state(s, (THIS, zenable, Number(value)))).unwrap();
        run(&mut held, &mut memory, |s| blocks::capture_state_block(s, (THIS, token))).unwrap();
        run(&mut held, &mut memory, |s| state::set_render_state(s, (THIS, zenable, Number(!value)))).unwrap();
        run(&mut held, &mut memory, |s| blocks::apply_state_block(s, (THIS, token))).unwrap();
        prop_assert_eq!(read(&mut held, &mut memory), value);
        prop_assert_eq!(run(&mut held, &mut memory, |s| blocks::delete_state_block(s, (THIS, token))).unwrap().value, DD_OK);
        prop_assert_eq!(run(&mut held, &mut memory, |s| blocks::delete_state_block(s, (THIS, token))).unwrap().value, D3DERR_INVALIDSTATEBLOCK);
        let made = run(&mut held, &mut memory, |s| blocks::create_state_block(s, (THIS, ValueType(block), DATA))).unwrap();
        prop_assert_eq!(made.value, if block < 4 { DD_OK } else { E_INVALIDARG });
    }

    #[test]
    fn ddraw_scenes_and_queries_answer(begins in proptest::collection::vec(any::<bool>(), 0..8)) {
        let (mut held, mut memory) = (devices(Rasterizer::Rgb, false), memory());
        let mut inside = false;
        for begin in begins {
            let answer = run(&mut held, &mut memory, |s| if begin { state::begin_scene(s, (THIS,)) } else { state::end_scene(s, (THIS,)) }).unwrap();
            prop_assert_eq!(answer.value == DD_OK, inside != begin);
            prop_assert_eq!(state::scene(inside, if begin { state::Turn::Begin } else { state::Turn::End }), (begin, answer.value));
            inside = begin;
        }
        run(&mut held, &mut memory, |s| state::get_render_target(s, (THIS, OUT))).unwrap();
        prop_assert_eq!(word(&mut memory, OUT), TARGET);
        run(&mut held, &mut memory, |s| state::get_direct3d(s, (THIS, OUT))).unwrap();
        prop_assert_eq!(word(&mut memory, OUT), DIRECT3D);
        prop_assert_eq!(held.objects.get(&TARGET).unwrap().refs, 2);
        run(&mut held, &mut memory, |s| state::validate_device(s, (THIS, DATA))).unwrap();
        prop_assert_eq!(word(&mut memory, DATA), 1);
        prop_assert_eq!(run(&mut held, &mut memory, |s| clip::pre_load(s, (THIS, ComObject(0)))).unwrap().value, DD_OK);
    }

    #[test]
    fn ddraw_clipping_comes_back(flags in 0..8_u32, status in any::<u32>(), plane in any::<[u32; 4]>(), index in any::<u32>(), info in 0..6_u32) {
        let (mut held, mut memory) = (devices(Rasterizer::Rgb, false), memory());
        place(&mut memory, DATA, &[flags, status, plane[0], plane[1], plane[2], plane[3]]);
        let set = run(&mut held, &mut memory, |s| clip::set_clip_status(s, (THIS, DATA))).unwrap();
        prop_assert_eq!(set.value, if flags & !3 == 0 { DD_OK } else { E_INVALIDARG });
        run(&mut held, &mut memory, |s| clip::get_clip_status(s, (THIS, OUT))).unwrap();
        let kept = set.value == DD_OK && flags & 1 != 0;
        prop_assert_eq!(word(&mut memory, Va::new(OUT.get().saturating_add(4))), if kept { status } else { 0 });
        place(&mut memory, KEY, &plane);
        run(&mut held, &mut memory, |s| clip::set_clip_plane(s, (THIS, Index(index), KEY))).unwrap();
        run(&mut held, &mut memory, |s| clip::get_clip_plane(s, (THIS, Index(index), OUT))).unwrap();
        prop_assert_eq!(word(&mut memory, OUT), plane[0]);
        let asked = run(&mut held, &mut memory, |s| clip::get_info(s, (THIS, ValueType(info), OUT, DataLength(8)))).unwrap();
        prop_assert_eq!(asked.value == 1, (1..=3).contains(&info));
        prop_assert_eq!(word(&mut memory, OUT), 0);
        let empty = run(&mut held, &mut memory, |s| clip::get_info(s, (THIS, ValueType(info), OUT, DataLength(0)))).unwrap();
        prop_assert_ne!(empty.value, DD_OK);
    }

    #[test]
    fn ddraw_matrices_answer(matrix in any::<[u32; 16]>(), handle in 2..9_u32) {
        let (mut held, mut memory) = (devices(Rasterizer::Rgb, true), memory());
        let initialized = run(&mut held, &mut memory, |s| matrices::initialize_device_first(s, (THIS, SIZE, KEY, DATA))).unwrap();
        prop_assert_eq!(initialized.value, DDERR_ALREADYINITIALIZED);
        run(&mut held, &mut memory, |s| matrices::create_matrix(s, (THIS, OUT))).unwrap();
        let made = Index(word(&mut memory, OUT));
        place(&mut memory, DATA, &matrix);
        run(&mut held, &mut memory, |s| matrices::set_matrix(s, (THIS, made, DATA))).unwrap();
        run(&mut held, &mut memory, |s| matrices::get_matrix(s, (THIS, made, KEY))).unwrap();
        prop_assert_eq!(word(&mut memory, KEY), matrix[0]);
        run(&mut held, &mut memory, |s| matrices::delete_matrix(s, (THIS, made))).unwrap();
        prop_assert!(run(&mut held, &mut memory, |s| matrices::delete_matrix(s, (THIS, Index(made.0.saturating_add(handle))))).is_err());
    }

    #[test]
    fn ddraw_materials_and_lamps_come_back(bits in any::<[u32; 17]>(), index in any::<u32>(), on in any::<bool>()) {
        let (mut held, mut memory) = (devices(Rasterizer::Rgb, false), memory());
        place(&mut memory, DATA, &bits);
        run(&mut held, &mut memory, |s| shading::set_material(s, (THIS, DATA))).unwrap();
        run(&mut held, &mut memory, |s| shading::get_material(s, (THIS, OUT))).unwrap();
        prop_assert_eq!(word(&mut memory, OUT), bits[0]);
        let mut lamp = [0_u32; 26];
        lamp[0] = 1;
        place(&mut memory, KEY, &lamp);
        prop_assert_eq!(run(&mut held, &mut memory, |s| shading::set_light(s, (THIS, Index(index), KEY))).unwrap().value, DD_OK);
        run(&mut held, &mut memory, |s| shading::get_light(s, (THIS, Index(index), OUT))).unwrap();
        prop_assert_eq!(word(&mut memory, OUT), 1);
        run(&mut held, &mut memory, |s| shading::light_enable(s, (THIS, Index(index), Bool32(u32::from(on))))).unwrap();
        run(&mut held, &mut memory, |s| shading::get_light_enable(s, (THIS, Index(index), OUT))).unwrap();
        prop_assert_eq!(word(&mut memory, OUT), if on { 0x80 } else { 0 });
        lamp[0] = 3;
        place(&mut memory, KEY, &lamp);
        prop_assert_eq!(run(&mut held, &mut memory, |s| shading::set_light(s, (THIS, Index(index), KEY))).unwrap().value, E_INVALIDARG);
    }

    #[test]
    fn ddraw_stage_states_come_back(stage in 0..4_u32, index in 0..24_u32, value in any::<u32>(), sixth in any::<bool>()) {
        let (mut held, mut memory) = (devices(Rasterizer::Rgb, sixth), memory());
        run(&mut held, &mut memory, |s| shading::set_texture_stage_state(s, (THIS, Index(stage), ValueType(index), Number(value)))).unwrap();
        for at in shading::written(index).into_iter().flatten().filter(|at| !sixth || *at == index) {
            run(&mut held, &mut memory, |s| shading::get_texture_stage_state(s, (THIS, Index(stage), ValueType(at), OUT))).unwrap();
            prop_assert_eq!(word(&mut memory, OUT), value);
        }
        prop_assert!(run(&mut held, &mut memory, |s| shading::get_texture_stage_state(s, (THIS, Index(stage), ValueType(index), Va::new(0)))).is_err());
        run(&mut held, &mut memory, |s| shading::get_texture(s, (THIS, Index(stage), DATA))).unwrap();
        prop_assert_eq!(word(&mut memory, DATA), 0);
        held.device7_mut(THIS.0).unwrap().textures.push((stage, TARGET));
        run(&mut held, &mut memory, |s| shading::get_texture(s, (THIS, Index(stage), DATA))).unwrap();
        prop_assert_eq!(word(&mut memory, DATA), TARGET);
    }

    #[test]
    fn ddraw_early_states_come_back(index in 1..12_u32, value in any::<u32>()) {
        let (mut held, mut memory) = (devices(Rasterizer::Rgb, true), memory());
        run(&mut held, &mut memory, |s| early_calls::get_render_state_early(s, (THIS, ValueType(index), OUT))).unwrap();
        prop_assert_eq!(word(&mut memory, OUT), 0);
        prop_assert_eq!(run(&mut held, &mut memory, |s| early_calls::get_render_state_early(s, (THIS, ValueType(0), OUT))).unwrap().value, E_INVALIDARG);
        let known = (1..=8).contains(&index);
        let material = if index == 1 { 0 } else { value };
        let set = run(&mut held, &mut memory, |s| early_calls::set_light_state(s, (THIS, ValueType(index), Number(material))));
        prop_assert_eq!(set.is_ok(), known);
        let got = run(&mut held, &mut memory, |s| early_calls::get_light_state(s, (THIS, ValueType(index), OUT))).unwrap();
        if got.value == DD_OK {
            prop_assert_eq!(word(&mut memory, OUT), material);
        }
        place(&mut memory, DATA, &[crate::tracking::STATS_BYTES]);
        prop_assert_eq!(run(&mut held, &mut memory, |s| early_calls::get_stats_early(s, (THIS, DATA))).unwrap().value, DD_OK);
        place(&mut memory, DATA, &[252]);
        place(&mut memory, KEY, &[if value % 2 == 0 { 172 } else { 100 }]);
        let caps = run(&mut held, &mut memory, |s| early_calls::get_caps_early(s, (THIS, DATA, KEY))).unwrap().value;
        prop_assert_eq!(caps, if value % 2 == 0 { DD_OK } else { E_INVALIDARG });
        let swapped = run(&mut held, &mut memory, |s| crate::legacy::calls::swap_texture_handles(s, (THIS, ComObject(TARGET), ComObject(TARGET))));
        prop_assert_eq!(swapped.unwrap().value, DD_OK);
        prop_assert_eq!(run(&mut held, &mut memory, |s| early_calls::get_stats_early(s, (THIS, Va::new(0)))).unwrap().value, E_INVALIDARG);
        run(&mut held, &mut memory, |s| early_calls::get_texture_handle(s, (ComObject(TARGET), THIS, OUT))).unwrap();
        prop_assert_ne!(word(&mut memory, OUT), 0);
    }

    #[test]
    fn ddraw_materials_and_lights_of_direct3d_come_back(color in any::<u32>()) {
        let (mut held, mut memory) = (devices(Rasterizer::Rgb, true), memory());
        let material = Material { owner: Owner::borrowed(0), words: [0; 20], version: MaterialVersion::Third, faces: Known::default() };
        held.objects.insert(0x43, Object { refs: 1, kind: Kind::Material(Box::new(material)), serial: 3 });
        held.objects.insert(0x44, Object { refs: 1, kind: Kind::Light(Light { owner: Owner::borrowed(0), words: Vec::new(), viewport: None }), serial: 4 });
        let (material, light) = (ComObject(0x43), ComObject(0x44));
        let mut words = [color; 20];
        words[0] = 80;
        place(&mut memory, DATA, &words);
        prop_assert_eq!(run(&mut held, &mut memory, |s| calls::set_d3d_material(s, (material, DATA))).unwrap().value, DD_OK);
        place(&mut memory, OUT, &[80]);
        run(&mut held, &mut memory, |s| calls::get_d3d_material(s, (material, OUT))).unwrap();
        prop_assert_eq!(word(&mut memory, Va::new(OUT.get().saturating_add(4))), color);
        run(&mut held, &mut memory, |s| calls::get_material_handle(s, (material, THIS, KEY))).unwrap();
        prop_assert_eq!(word(&mut memory, KEY), 0x43);
        prop_assert_eq!(held.material(0x43).unwrap().words[1], color);
        prop_assert!(held.light_mut(0x44).is_ok());
        place(&mut memory, DATA, &[0]);
        prop_assert_eq!(run(&mut held, &mut memory, |s| calls::set_d3d_light(s, (light, DATA))).unwrap().value, E_INVALIDARG);
        place(&mut memory, OUT, &[0]);
        prop_assert_eq!(run(&mut held, &mut memory, |s| calls::get_d3d_light(s, (light, OUT))).unwrap().value, E_INVALIDARG);
    }
}


proptest! {
    /// 測った装置の能力は 236 バイトを書き、ほかの装置は止まる。
    #[test]
    fn the_caps_are_written_for_measured_devices(rasterizer in rasterizers()) {
        let mut held = devices(rasterizer, false);
        let mut bytes = memory();
        let answered = run(&mut held, &mut bytes, |state| super::get_device_caps(state, (THIS, OUT)));
        let measured = matches!(rasterizer, Rasterizer::Rgb | Rasterizer::Mmx | Rasterizer::Hal);
        prop_assert_eq!(answered.is_ok(), measured);
    }

    /// 古い装置の状態は置いた値が残り、番号 0 は E_INVALIDARG。
    #[test]
    fn an_early_state_is_kept(index in 2_u32..136, value in any::<u32>()) {
        let mut held = devices(Rasterizer::Rgb, true);
        let mut bytes = memory();
        let set = run(&mut held, &mut bytes, |state| early_calls::set_render_state_early(state, (THIS, ValueType(index), Number(value))));
        prop_assert_eq!(set.map(|answer| answer.value).ok(), Some(DD_OK));
        let kept = held.any_device7(THIS.0).map(|device| device.states.get(usize::try_from(index).unwrap_or(0)).copied()).ok().flatten();
        prop_assert_eq!(kept, Some(value));
        let none = run(&mut held, &mut bytes, |state| early_calls::set_render_state_early(state, (THIS, ValueType(0), Number(value))));
        prop_assert_eq!(none.map(|answer| answer.value).ok(), Some(E_INVALIDARG));
    }
}
