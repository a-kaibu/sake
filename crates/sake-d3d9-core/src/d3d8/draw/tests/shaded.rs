//! 処理した頂点の描画と、飛ばす描画と、据えた段の性質。

use super::*;

proptest! {
    #![proptest_config(ProptestConfig::with_cases(500))]

    /// 使う段の数は、色の演算が DISABLE の初めの段まで。標本できるテクスチャは、画素シェーダーがあれば全ての段。
    #[test]
    fn bound_textures_follow_the_used_stages(changes in steps(), off in 0..9u32, shader in prop_oneof![Just(0u32), 1..100u32]) {
        let mut state = State::new(Values::new(), PLAIN);
        change(&mut state, &changes);
        let ops: Vec<_> = (0..8u32).map(|stage| (Key::Stage(stage, 1), vec![if stage == off { 1 } else { 2 }])).collect();
        change(&mut state, &ops);
        change(&mut state, &[(Key::PixelShader, vec![shader])]);
        prop_assert_eq!(stages_on(&state), off.min(8));
        let used = if shader == 0 { off.min(8) } else { 8 };
        let expected: Vec<u32> = (0..used).map(|stage| state.word(Key::Texture(stage), 0)).collect();
        let found = bound(&state);
        prop_assert_eq!(found.as_slice(), expected.as_slice());
    }

    /// 描かずに済ませるのは、頂点をソフトウェアで処理する装置の、数が 0 の描画だけ。
    #[test]
    fn only_an_empty_software_draw_is_skipped(software in prop_oneof![Just(0u32), any::<u32>()], used in prop_oneof![Just(0u32), any::<u32>()]) {
        let mut state = State::new(Values::new(), PLAIN);
        change(&mut state, &[(Key::Render(SOFTWARE_VERTICES), vec![software])]);
        prop_assert_eq!(is_skipped(&state, used), used == 0 && software != 0);
    }

    /// 番号の混ぜと、順に混ぜる重みが番号の語にかかる混ぜだけを止める。
    #[test]
    fn only_blends_that_differ_from_windows_are_refused(blend in prop_oneof![0..4u32, Just(255u32), Just(256u32)], indexed in any::<bool>(), (plain, betas) in proptest::sample::select(vec![(6u32, 1u32), (8, 2), (10, 3), (12, 4), (14, 5)]), numbered in any::<bool>()) {
        let mut state = State::new(Values::new(), PLAIN);
        change(&mut state, &[(Key::Render(151), vec![blend]), (Key::Render(167), vec![u32::from(indexed)])]);
        let fvf = plain | if numbered { 0x1000 } else { 0 };
        let layout = Layout::of(fvf).expect("重みのある形");
        let expected = if blend == 0 {
            None
        } else if indexed {
            Some(Refusal::IndexedBlend)
        } else {
            (numbered && (1..=3).contains(&blend) && blend >= betas).then_some(Refusal::PackedWeight)
        };
        prop_assert_eq!(refused_blend(&state, layout), expected);
    }

    /// 頂点シェーダーの出力の変換は、切り取りの面が有効なら答えず、ほかは今のビューポートと D3DRS_CLIPPING を返す。
    #[test]
    fn a_shaded_view_refuses_clip_planes(planes in prop_oneof![Just(0u32), 1..64u32], clipping in any::<bool>(), (width, height) in (1..2000u32, 1..2000u32)) {
        let mut state = State::new(Values::new(), Setup { width, height, ..PLAIN });
        change(&mut state, &[(Key::Render(152), vec![planes]), (Key::Render(136), vec![u32::from(clipping)])]);
        let made = shaded_view(&state);
        prop_assert_eq!(made.is_some(), planes == 0);
        prop_assert!(made.is_none_or(|(_, clip)| clip == clipping));
        let view = full_view(Size { width, height });
        prop_assert_eq!(state.value(Key::Viewport), Some(view.as_slice()));
    }

    /// 頂点シェーダーの出力を描くと、同じ切り取りの空間の位置と色を持つ頂点を、動かさずに固定の計算で描くのと同じ画素を塗る。
    /// 無い番号の頂点は拒む。
    #[test]
    fn shaded_vertices_paint_like_unmoved_ones(points in vec((-40i8..40, -40i8..40, 0u8..=16), 3..9), colors in vec(any::<u32>(), 9), beyond in proptest::bool::weighted(0.1)) {
        let mut state = state();
        // XYZ | DIFFUSE、光も切り取りも無し、行列は単位行列。
        change(&mut state, &[(Key::VertexShader, vec![0x42]), (Key::Render(137), vec![0])]);
        let place = |(x, y, z): (i8, i8, u8)| [f32::from(x) / 32.0, f32::from(y) / 32.0, f32::from(z) / 16.0];
        let made: Vec<Shaded> = points.iter().zip(&colors).map(|(point, color)| {
            let ([x, y, z], [blue, green, red, alpha]) = (place(*point), color.to_le_bytes().map(|byte| f32::from(byte) / 255.0));
            Shaded { position: [x, y, z, 1.0], diffuse: Some([red, green, blue, alpha]), ..Shaded::default() }
        }).collect();
        let pool: Vec<u8> = points.iter().zip(&colors).flat_map(|(point, color)| place(*point).map(f32::to_bits).into_iter().chain([*color])).flat_map(u32::to_le_bytes).collect();
        let every: Vec<u32> = (0..number(points.len())).collect();
        let triangles = number(points.len()).saturating_sub(2);
        let plain = painted_from(&scene(&state), (STRIP, triangles), (&pool, 16), &every);
        let mut order: Vec<usize> = (0..points.len()).collect();
        if beyond {
            order[0] = points.len();
        }
        let mut pixels = blank();
        let plan = Plan::new(Call { kind: STRIP, count: triangles, fvf: None }).expect("測った組").expect("描ける組");
        let drawn = plan.paint_shaded(&scene(&state), &mut target(&mut pixels), &made, &order);
        if beyond {
            prop_assert_eq!(drawn, Err(Refusal::Vertex));
        } else {
            prop_assert_eq!(drawn.map(|drawn| drawn.then_some(pixels)), plain);
        }
    }

    /// 頂点シェーダーの出力の描画は、切り取りの面が一つでも有効なら名前を付けて止める。
    #[test]
    fn a_plane_stops_shader_draws(planes in prop_oneof![Just(0u32), 1..64u32]) {
        let mut state = state();
        change(&mut state, &[(Key::Render(152), vec![planes])]);
        let made = vec![Shaded { position: [0.0, 0.0, 0.5, 1.0], ..Shaded::default() }; 3];
        let mut pixels = blank();
        let plan = Plan::new(Call { kind: LIST, count: 1, fvf: None }).expect("測った組").expect("描ける組");
        let drawn = plan.paint_shaded(&scene(&state), &mut target(&mut pixels), &made, &[0, 1, 2]);
        prop_assert_eq!(drawn.err(), (planes != 0).then_some(Refusal::ShaderPlane));
    }

    /// 固定の計算の変換は、行列を掛けた位置を、頂点シェーダーが切り取りの空間へ書いたのと同じ画面の位置にする。
    #[test]
    fn processing_places_like_a_shader(points in vec([-16i8..16, -16i8..16, 0i8..16], 1..6), [across, down] in [-8i8..8, -8i8..8], scale in 1u8..4, clipping: bool, (width, height) in (1..512u32, 1..512u32)) {
        let mut state = State::new(Values::new(), Setup { width, height, ..PLAIN });
        let [across, down, scale] = [f32::from(across), f32::from(down), f32::from(scale)];
        let world = [scale, 0.0, 0.0, 0.0, 0.0, scale, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, across, down, 0.0, 1.0];
        change(&mut state, &[(Key::Render(137), vec![0]), (Key::Render(136), vec![u32::from(clipping)]), (Key::Transform(256), world.map(f32::to_bits).to_vec())]);
        let (from, to) = (Layout::of(2).expect("XYZ"), Layout::of(4).expect("XYZRHW"));
        let vertices: Vec<Vec<u32>> = points.iter().map(|point| point.map(|at| f32::from(at).to_bits()).to_vec()).collect();
        let mut out = vec![0; points.len() << 2];
        prop_assert_eq!(process(&state, from).expect("測った状態").write(&vertices, to, true, &mut out), Some(()));
        let (view, clips) = shaded_view(&state).expect("測った状態");
        for (point, room) in points.iter().zip(out.as_chunks::<4>().0) {
            let [x, y, z] = point.map(f32::from);
            let mut wanted = [0; 4];
            to.write_shaded(&Shaded { position: [x * scale + across, y * scale + down, z, 1.0], ..Shaded::default() }, view, clips, &mut wanted);
            prop_assert_eq!(room.map(f32::from_bits), wanted.map(f32::from_bits));
        }
    }
}
