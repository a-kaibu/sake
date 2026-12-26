//! 形を描く試験。面は 8x8 で、座標は画素の単位。

use crate::frame::Dims;
use crate::shared::Shared;
use crate::command::{Command, Given};
use crate::context::Context;
use crate::enable::Cap;
use crate::error::GlError;
use crate::format::{Depth, Number};
use crate::frame::{Frame, Plane};
use crate::matrix::Planes;
use crate::names::{Compare, Face, PolygonMode, Primitive, Shade};

const RED: [f32; 4] = [1.0, 0.0, 0.0, 1.0];
const GREEN: [f32; 4] = [0.0, 1.0, 0.0, 1.0];

/// 番号 `number` の形式の面と文脈。
struct Scene {
    context: Context,
    frame: Frame,
}

impl Scene {
    fn new(number: u32) -> Scene {
        let format = Number::new(number).unwrap().format();
        let mut context = Context::new(format, Dims { width: 8, height: 8 });
        for command in [Command::MatrixMode(0x1701), Command::Ortho(Planes { left: 0.0, right: 8.0, bottom: 0.0, top: 8.0, near: -1.0, far: 1.0 }), Command::MatrixMode(0x1700), Command::Enable(Cap::Dither.word(), false)] {
            context.apply(&mut Shared::default(), &command).unwrap();
        }
        Scene { context, frame: Frame::new(format, Dims { width: 8, height: 8 }) }
    }

    fn on(mut self, caps: &[Cap]) -> Scene {
        for cap in caps {
            self.context.groups.enables.switch(*cap, true);
        }
        self
    }

    fn with(mut self, commands: &[Command]) -> Scene {
        for command in commands {
            self.context.apply(&mut Shared::default(), command).unwrap();
        }
        self
    }

    /// 色と位置の組 `points` の形を描き、行ごとの絵 (上の行から。塗った画素は赤・緑・混ざりの頭文字) を返す。
    fn draw(&mut self, primitive: u32, points: &[([f32; 4], [f32; 3])]) -> Vec<String> {
        self.context.apply(&mut Shared::default(), &Command::Begin(primitive)).unwrap();
        for (color, [x, y, z]) in points {
            self.context.apply(&mut Shared::default(), &Command::Color(*color)).unwrap();
            self.context.apply(&mut Shared::default(), &Command::Vertex([*x, *y, *z, 1.0])).unwrap();
        }
        let (primitive, vertices) = self.context.end().unwrap();
        self.context.draw(&Shared::default(), &mut self.frame, primitive, &vertices);
        self.picture()
    }

    fn picture(&self) -> Vec<String> {
        let shown = |raw: &u32| match raw & 0x00ff_ffff {
            0 => '.',
            0x00ff_0000 => 'R',
            0x0000_ff00 => 'G',
            _ => 'x',
        };
        (0..8).rev().map(|y| self.frame.line(Plane::Front, y).iter().map(shown).collect()).collect()
    }

    fn lit(&self) -> usize {
        self.frame.pixels(Plane::Front).iter().filter(|raw| **raw & 0x00ff_ffff != 0).count()
    }
}

/// 一色の点の並び。
fn flat(points: &[[f32; 2]]) -> Vec<([f32; 4], [f32; 3])> {
    points.iter().map(|[x, y]| (RED, [*x, *y, 0.0])).collect()
}

#[test]
fn shapes_join_their_vertices() {
    let points = flat(&[[0.0, 0.0], [4.0, 0.0], [4.0, 4.0], [0.0, 4.0], [0.0, 8.0], [4.0, 8.0]]);
    let count = |primitive: u32| {
        let mut scene = Scene::new(1);
        scene.draw(primitive, &points);
        scene.lit()
    };
    // 点、線、輪、続く線、三角形、続く三角形、扇、四角形、続く四角形、多角形。
    assert_eq!([0, 1, 2, 3, 4, 5, 6, 7, 8, 9].map(count), [6, 12, 24, 19, 16, 24, 28, 16, 24, 28]);
    let mut scene = Scene::new(1);
    assert_eq!(scene.draw(7, &flat(&[[1.0, 1.0], [3.0, 1.0], [3.0, 2.0], [1.0, 2.0]])), ["........", "........", "........", "........", "........", "........", ".RR.....", "........"]);
    // 足りない頂点、窓の外の形、三度折れて窓を横切る形は描かない。
    for (primitive, points) in [(4, vec![[0.0, 0.0], [4.0, 0.0]]), (2, vec![[1.0, 1.0]]), (6, vec![]), (9, vec![[0.0, 0.0], [8.0, 8.0]]), (7, vec![[9.0, 0.0], [12.0, 0.0], [12.0, 8.0], [9.0, 8.0]]), (9, vec![[4.0, 0.0], [12.0, 0.0], [5.0, 4.0], [12.0, 8.0], [4.0, 8.0]])] {
        let mut scene = Scene::new(1);
        scene.draw(primitive, &flat(&points));
        assert_eq!(scene.lit(), 0, "{primitive}");
    }
    let mut hidden = Scene::new(1);
    hidden.context.groups.color.draw = crate::names::Side::None;
    hidden.draw(7, &points);
    assert_eq!(hidden.lit(), 0);
}

#[test]
fn shapes_are_taken_at_the_end() {
    let mut scene = Scene::new(1);
    let before = scene.context.clone();
    assert_eq!((scene.context.end(), &scene.context), (Err(GlError::InvalidOperation), &before));
    scene.context.apply(&mut Shared::default(), &Command::Vertex([1.0; 4])).unwrap();
    scene.context.apply(&mut Shared::default(), &Command::Begin(0)).unwrap();
    scene.context.apply(&mut Shared::default(), &Command::Vertex([1.0; 4])).unwrap();
    let (primitive, vertices) = scene.context.end().unwrap();
    assert_eq!((primitive, vertices.len(), scene.context.drawing), (Primitive::Points, 1, None));
}

#[test]
fn flat_shapes_take_one_color() {
    let points = [(RED, [0.0, 0.0, 0.0]), (GREEN, [8.0, 0.0, 0.0]), (GREEN, [8.0, 8.0, 0.0])];
    let mut scene = Scene::new(1);
    assert!(scene.draw(4, &points).concat().contains('x'));
    let mut scene = Scene::new(1);
    scene.context.groups.shade = Shade::Flat;
    assert!(!scene.draw(4, &points).concat().contains(['x', 'R']));
    // 多角形の色は初めの頂点のもの。霧が入っていれば、色は 1/32 を足して切り捨てる。
    let mut scene = Scene::new(1);
    scene.context.groups.shade = Shade::Flat;
    assert!(!scene.draw(9, &points).concat().contains(['x', 'G']));
    let half = [([0.499; 4], [0.0, 0.0, 0.0]); 3].iter().zip([[0.0, 0.0, 0.0], [8.0, 0.0, 0.0], [8.0, 8.0, 0.0]]).map(|((color, _), place)| (*color, place)).collect::<Vec<_>>();
    let red = |mut scene: Scene| {
        scene.draw(4, &half);
        scene.frame.line(Plane::Front, 0).last().copied().unwrap() & 0xff
    };
    assert_eq!((red(Scene::new(1)), red(Scene::new(1).on(&[Cap::Lighting]).with(&[Command::Enable(Cap::Lighting.word(), false)]))), (127, 127));
    assert_eq!(red(Scene::new(1).on(&[Cap::Fog]).with(&[Command::Fog(0xb62, Given::One(0.0))])), 127);
}

#[test]
fn points_are_squares_or_discs() {
    let mut scene = Scene::new(1).with(&[Command::PointSize(3.0)]);
    assert_eq!(scene.draw(0, &flat(&[[2.5, 2.5]])), ["........", "........", "........", "........", ".RRR....", ".RRR....", ".RRR....", "........"]);
    let mut disc = Scene::new(1).with(&[Command::PointSize(4.0)]).on(&[Cap::PointSmooth, Cap::Blend]);
    disc.context.apply(&mut Shared::default(), &Command::BlendFunc(0x302, 0x303)).unwrap();
    assert_eq!(disc.draw(0, &flat(&[[4.0, 4.0]]))[2], "..xxxx..");
    let red = |x: usize| disc.frame.line(Plane::Front, 2)[x] >> 16;
    assert!(red(2) < red(3) && red(3) == red(4));
    // 霧の中では霧の色になる。
    let mut fogged = Scene::new(1).on(&[Cap::Fog]).with(&[Command::Fog(0xb65, Given::One(9729.0)), Command::Fog(0xb63, Given::One(-2.0)), Command::Fog(0xb64, Given::One(-1.0)), Command::Fog(0xb66, Given::Many([0.0, 1.0, 0.0, 1.0]))]);
    assert_eq!(fogged.draw(0, &flat(&[[0.5, 7.5]]))[0], "G.......");
    let mut outside = Scene::new(1).with(&[Command::PointSize(9.0)]);
    outside.draw(0, &flat(&[[-0.5, 2.5]]));
    assert_eq!(outside.lit(), 0);
}

#[test]
fn lines_take_their_course() {
    let ends = [(RED, [1.5, 1.5, 0.0]), (GREEN, [6.5, 1.5, 0.0])];
    let row = |mut scene: Scene| scene.draw(1, &ends)[6].clone();
    let flat = || Scene::new(1).with(&[Command::ShadeModel(0x1d00)]);
    assert_eq!(row(Scene::new(1)), ".Rxxxx..");
    // 平らな線: GDI の線は終わりの色、奥行きの検査の細い線は初めの色、画素の演算があれば終わりの色。
    assert_eq!([row(flat()), row(flat().on(&[Cap::LineSmooth]))], [".GGGGG..", ".RRRRR.."]);
    let mut tested = flat().on(&[Cap::DepthTest]);
    tested.context.groups.depth.compare = Compare::Always;
    assert_eq!(row(tested), ".RRRRR..");
    assert_eq!(row(flat().on(&[Cap::StencilTest])), ".GGGGG..");
    // 破線は GL_LINES の線ごとに始めから、続く線では続けて数える。
    let dashed = || flat().on(&[Cap::LineStipple]).with(&[Command::LineStipple(2, 0x5555)]);
    assert_eq!(row(dashed()), ".GG..G..");
    let strip = [(RED, [1.5, 1.5, 0.0]), (RED, [2.5, 1.5, 0.0]), (RED, [6.5, 1.5, 0.0])];
    assert_eq!([dashed().draw(1, &strip)[6].clone(), dashed().draw(3, &strip)[6].clone()], [".R......", ".RR..R.."]);
    // 太さは丸めて、横切る向きに並べる。
    for scene in [flat(), Scene::new(1)] {
        let mut wide = scene.with(&[Command::LineWidth(2.6)]);
        let picture = wide.draw(1, &ends);
        assert_eq!((picture[5].len(), wide.lit()), (8, 15), "{picture:?}");
    }
    let mut upright = flat().with(&[Command::LineWidth(3.0)]);
    assert_eq!(upright.draw(1, &[(RED, [4.5, 1.5, 0.0]), (RED, [4.5, 3.5, 0.0])])[5], "...RRR..");
}

#[test]
fn slanted_shapes_change_their_depth() {
    for number in [1, 2] {
        let mut scene = Scene::new(number).with(&[Command::ClearDepth(1.0)]).on(&[Cap::DepthTest]);
        scene.context.groups.depth.compare = Compare::Always;
        scene.draw(7, &[(RED, [0.0, 0.0, 1.0]), (RED, [8.0, 0.0, -1.0]), (RED, [8.0, 8.0, -1.0]), (RED, [0.0, 8.0, 1.0])]);
        let depths: Vec<f64> = (0..8).map(|x| f64::from(u32::try_from(scene.frame.depth_at(x)).unwrap()) / if number == 1 { 4_294_967_296.0 } else { 65536.0 }).collect();
        for (at, depth) in (0u8..).zip(&depths) {
            assert!((depth - (f64::from(at) + 0.5) / 8.0).abs() < 0.07, "{depths:?}");
        }
        scene.draw(1, &[(RED, [0.5, 0.5, -0.75]), (RED, [7.5, 0.5, 0.75])]);
        let depths = [0, 3, 6].map(|x| scene.frame.depth_at(x));
        assert!(depths.is_sorted_by(|left, right| left > right), "{number} {depths:?}");
    }
}

#[test]
fn offsets_move_the_depth() {
    let depth = |number: u32, caps: &[Cap], mode: u32, far: f32| {
        let mut scene = Scene::new(number).on(caps).on(&[Cap::DepthTest]).with(&[Command::PolygonOffset([1.0, 4.0]), Command::PolygonMode(0x408, mode)]);
        scene.context.groups.depth.compare = Compare::Always;
        scene.draw(7, &[(RED, [0.25, 0.25, 0.0]), (RED, [7.75, 0.25, 0.0]), (RED, [7.75, 7.75, far]), (RED, [0.25, 7.75, far])]);
        scene.frame.depth_at(0)
    };
    for number in [1, 2] {
        for (cap, mode) in [(Cap::PolygonOffsetFill, 0x1b02), (Cap::PolygonOffsetLine, 0x1b01), (Cap::PolygonOffsetPoint, 0x1b00)] {
            for far in [0.0, -0.5] {
                assert!(depth(number, &[cap], mode, far) > depth(number, &[], mode, far), "{number} {cap:?} {far}");
            }
        }
    }
    // 16 ビットの面で範囲を超えたずれは 0 になる。
    let mut scene = Scene::new(2).on(&[Cap::DepthTest, Cap::PolygonOffsetFill]).with(&[Command::PolygonOffset([0.0, 40000.0])]);
    assert_eq!(scene.context.format.depth, Depth::Bits16);
    scene.context.groups.depth.compare = Compare::Always;
    scene.draw(7, &flat(&[[0.0, 0.0], [8.0, 0.0], [8.0, 8.0], [0.0, 8.0]]));
    assert_eq!(scene.frame.depth_at(0), 0);
}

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

#[test]
fn rectangles_have_a_way_through_never() {
    let mut scene = Scene::new(1).on(&[Cap::DepthTest]);
    scene.context.groups.depth.compare = Compare::Never;
    scene.context.apply(&mut Shared::default(), &Command::Color(RED)).unwrap();
    let mut count = |from, to| {
        scene.context.rectangle(&mut Shared::default(), &mut scene.frame, from, to);
        scene.lit()
    };
    assert_eq!([count([4.0, 4.0], [9.0, 9.0]), count([1.0, 1.0], [2.0, 2.0]), count([4.0, 4.0], [9.0, 9.0])], [0, 0, 16]);
    assert_eq!(scene.frame.depth_at(45), 0);
}

#[test]
fn hidden_pixels_move_the_line_forward() {
    let ends = [(RED, [1.5, 0.0, 0.0]), (GREEN, [4.0, 1.5, 0.0])];
    // 初めの画素 (1, -1) は面の下にある。次の画素は二つ目の色で、二つ目のビット。
    let mut scene = Scene::new(1);
    scene.draw(1, &ends);
    assert_eq!(scene.frame.line(Plane::Front, 0)[..4], [0, 0, 0x0098_6600, 0]);
    let mut scene = Scene::new(1).on(&[Cap::LineStipple]).with(&[Command::LineStipple(1, 1)]);
    assert_eq!((scene.draw(1, &ends), scene.lit()), (vec!["........".to_owned(); 8], 0));
}

#[test]
fn raster_positions_go_through_the_matrices() {
    let mut scene = Scene::new(1).with(&[Command::Color(GREEN)]);
    scene.context.move_raster([2.0, 3.0, 0.0, 1.0], 8);
    let raster = scene.context.groups.current.raster;
    assert_eq!((raster.valid, raster.window(8), raster.color), (true, [2.0, 3.0, 0.5], GREEN));
    scene.context.apply(&mut Shared::default(), &Command::Color(RED)).unwrap();
    scene.context.move_raster([9.0, 3.0, 0.0, 1.0], 8);
    let raster = scene.context.groups.current.raster;
    assert_eq!((raster.valid, raster.window(8), raster.color), (false, [2.0, 3.0, 0.5], GREEN));
    // 色は 0 から 1 に止め、w が 0 の原点は窓の中央になる。
    scene.context.apply(&mut Shared::default(), &Command::Color([1.5, -0.5, 0.0, 1.0])).unwrap();
    scene.context.move_raster([0.0; 4], 8);
    let raster = scene.context.groups.current.raster;
    assert_eq!((raster.valid, raster.window(8), raster.color), (true, [4.0, 4.0, 0.5], RED));
}

/// 乱数の入力で性質を確かめる。
mod random {
    use proptest::prelude::*;

    use super::{RED, Scene};
    use crate::shared::Shared;

    proptest! {
        /// glRect は角の順を入れ替えても、二辺の長さの積の画素を塗る。
        #[test]
        fn rectangles_cover_their_area([left, bottom, right, top] in proptest::array::uniform4(0u8..=8)) {
            let mut scene = Scene::new(1);
            scene.context.groups.current.color = RED;
            scene.context.rectangle(&mut Shared::default(), &mut scene.frame, [left, bottom].map(f32::from), [right, top].map(f32::from));
            prop_assert_eq!(scene.lit(), usize::from(left.abs_diff(right)).saturating_mul(usize::from(bottom.abs_diff(top))));
        }

        /// ラスタの位置は、見える範囲の点だけが使える。
        #[test]
        fn raster_positions_outside_the_view_are_not_used(x in -20.0f32..28.0, y in -20.0f32..28.0) {
            let mut scene = Scene::new(1);
            scene.context.move_raster([x, y, 0.0, 1.0], 8);
            let inside = |at: f32| (0.001..7.999).contains(&at);
            let outside = |at: f32| !(-0.001..=8.001).contains(&at);
            let valid = scene.context.groups.current.raster.valid;
            prop_assert!(!(inside(x) && inside(y)) || valid);
            prop_assert!(!(outside(x) || outside(y)) || !valid);
        }
    }
}
