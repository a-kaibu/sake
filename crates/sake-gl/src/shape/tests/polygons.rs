//! 多角形を描く試験。

use super::*;

#[test]
fn polygons_know_their_face() {
    let quad = flat(&[[0.0, 0.0], [8.0, 0.0], [8.0, 8.0], [0.0, 8.0]]);
    let back = flat(&[[0.0, 8.0], [8.0, 8.0], [8.0, 0.0], [0.0, 0.0]]);
    let lit = |points: &[([f32; 4], [f32; 3])], face: Face, smooth: bool| {
        let mut scene = Scene::new(1).on(&[Cap::CullFace]);
        scene.context.groups.enables.switch(Cap::PolygonSmooth, smooth);
        scene.context.groups.polygon.cull = face;
        scene.draw(7, points);
        scene.lit()
    };
    for smooth in [false, true] {
        assert_eq!([Face::Back, Face::Front, Face::FrontAndBack].map(|face| (lit(&quad, face, smooth), lit(&back, face, smooth))), [(64, 0), (0, 64), (0, 0)]);
    }
    // 両面の光では、裏は裏の材質の色になる。目の後ろの角があっても、見える所の回りで決まる。
    let mut scene = Scene::new(1).on(&[Cap::Lighting]).with(&[Command::Material(0x405, 0x1600, Given::Many(GREEN)), Command::Material(0x404, 0x1600, Given::Many(RED)), Command::LightModel(0xb52, Given::One(1.0)), Command::LightModel(0xb53, Given::Many([0.0; 4]))]);
    assert_eq!(scene.draw(7, &back)[0], "GGGGGGGG");
    assert_eq!(scene.draw(7, &quad)[0], "RRRRRRRR");
    let behind = |cull: Face| {
        let mut scene = Scene::new(1).on(&[Cap::CullFace]);
        scene.context.groups.polygon.cull = cull;
        scene.context.apply(&mut Shared::default(), &Command::Begin(4)).unwrap();
        for place in [[0.0, 0.0, 0.0, 1.0], [8.0, 0.0, 0.0, 1.0], [0.0, 8.0, 0.0, -0.5]] {
            scene.context.apply(&mut Shared::default(), &Command::Vertex(place)).unwrap();
        }
        let (primitive, vertices) = scene.context.end().unwrap();
        scene.context.draw(&Shared::default(), &mut scene.frame, primitive, &vertices);
        scene.lit() > 0
    };
    assert_ne!(behind(Face::Front), behind(Face::Back));
}

#[test]
fn outlines_follow_the_edge_flags() {
    let points = [[1.5, 1.5], [6.5, 1.5], [6.5, 6.5], [1.5, 6.5]];
    let draw = |mode: PolygonMode, flags: [u8; 4], commands: &[Command], caps: &[Cap]| {
        let mut scene = Scene::new(1).with(commands).on(caps);
        scene.context.groups.polygon.modes = [mode; 2];
        scene.context.apply(&mut Shared::default(), &Command::Color(RED)).unwrap();
        scene.context.apply(&mut Shared::default(), &Command::Begin(9)).unwrap();
        for ([x, y], flag) in points.into_iter().zip(flags) {
            scene.context.apply(&mut Shared::default(), &Command::Edge(flag)).unwrap();
            scene.context.apply(&mut Shared::default(), &Command::Vertex([x, y, 0.0, 1.0])).unwrap();
        }
        let (primitive, vertices) = scene.context.end().unwrap();
        scene.context.draw(&Shared::default(), &mut scene.frame, primitive, &vertices);
        scene.lit()
    };
    assert_eq!([draw(PolygonMode::Point, [1; 4], &[], &[]), draw(PolygonMode::Point, [1, 0, 1, 0], &[], &[])], [4, 2]);
    assert_eq!([draw(PolygonMode::Line, [1; 4], &[], &[]), draw(PolygonMode::Line, [1, 0, 0, 0], &[], &[])], [20, 5]);
    // 太い縁と滑らかな縁も、印のある辺だけ。
    let wide = [Command::LineWidth(3.0)];
    let all = draw(PolygonMode::Line, [1; 4], &wide, &[]);
    assert!(all > 48 && draw(PolygonMode::Line, [1, 0, 0, 0], &wide, &[]) == 15, "{all}");
    let soft = draw(PolygonMode::Line, [1; 4], &[], &[Cap::LineSmooth]);
    assert!(draw(PolygonMode::Line, [1, 0, 0, 0], &[], &[Cap::LineSmooth]) * 3 < soft, "{soft}");
    assert_eq!(draw(PolygonMode::Line, [1; 4], &wide, &[Cap::Fog]), all);
}

#[test]
fn polygons_show_their_stipple() {
    let mut scene = Scene::new(1).on(&[Cap::PolygonStipple]);
    scene.context.groups.stipple = core::array::from_fn(|row| if row % 2 == 0 { 0x5555_5555 } else { 0 });
    let picture = scene.draw(7, &flat(&[[0.0, 0.0], [8.0, 0.0], [8.0, 8.0], [0.0, 8.0]]));
    assert_eq!((picture[7].as_str(), picture[6].as_str()), ("R.R.R.R.", "........"));
}

#[test]
fn smooth_shapes_cover_their_edges() {
    let blended = |cap: Cap| {
        let mut scene = Scene::new(1).on(&[cap, Cap::Blend]);
        scene.context.apply(&mut Shared::default(), &Command::BlendFunc(0x302, 0x303)).unwrap();
        scene
    };
    let red = |scene: &Scene, x: usize, y: u32| scene.frame.line(Plane::Front, y)[x] >> 16 & 0xff;
    // 半分だけ掛かる画素は半分の色になる。
    let mut half = blended(Cap::PolygonSmooth);
    half.draw(7, &flat(&[[1.0, 1.0], [3.5, 1.0], [3.5, 3.0], [1.0, 3.0]]));
    assert_eq!([red(&half, 3, 1), red(&half, 4, 1)], [127, 0]);
    assert!(red(&half, 2, 1) > 127);
    // 割合の見えない矩形は、触れる画素を全て塗る。
    let mut whole = Scene::new(1).on(&[Cap::PolygonSmooth]);
    let picture = whole.draw(7, &flat(&[[1.2, 1.2], [3.5, 1.2], [3.5, 2.9], [1.2, 2.9]]));
    assert_eq!((picture[5].as_str(), picture[6].as_str(), whole.lit()), (".RRR....", ".RRR....", 6));
    // 三角形・霧・奥行き・番号の形式。
    let mut deep = Scene::new(1).on(&[Cap::PolygonSmooth, Cap::DepthTest, Cap::Fog]).with(&[Command::Fog(0xb62, Given::One(0.0)), Command::Hint(0xc53, 0x1102)]);
    deep.context.groups.depth.compare = Compare::Always;
    deep.draw(4, &[(RED, [0.0, 0.0, 0.0]), (GREEN, [8.0, 0.0, 0.0]), (RED, [0.0, 8.0, 0.0])]);
    assert_eq!((deep.frame.depth_at(9), red(&deep, 0, 0) > 200), (1 << 31, true));
    let mut numbered = Scene::new(29).on(&[Cap::PolygonSmooth]).with(&[Command::Index(32.0)]);
    numbered.draw(4, &flat(&[[0.0, 0.0], [8.0, 0.0], [0.0, 8.0]]));
    assert_eq!(numbered.frame.line(Plane::Front, 1)[1], 47);
    // 線: 速い道と、太い線・破線・アルファのある面の道。
    let ends = flat(&[[1.5, 2.0], [6.5, 2.0]]);
    let mut thin = blended(Cap::LineSmooth);
    thin.draw(1, &flat(&[[1.5, 2.5], [6.5, 2.5]]));
    assert_eq!([red(&thin, 3, 1), red(&thin, 3, 2)], [126, 125]);
    let mut wide = blended(Cap::LineSmooth).with(&[Command::LineWidth(2.0)]);
    wide.draw(1, &ends);
    assert_eq!([0, 1, 2, 3].map(|y| red(&wide, 3, y)), [0, 255, 255, 0]);
    let mut dashed = blended(Cap::LineSmooth).on(&[Cap::LineStipple]).with(&[Command::LineWidth(2.0), Command::LineStipple(2, 0x5555)]);
    dashed.draw(3, &ends);
    assert!(red(&dashed, 2, 1) > red(&dashed, 4, 1));
}
