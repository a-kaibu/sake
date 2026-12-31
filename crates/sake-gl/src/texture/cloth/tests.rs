//! テクスチャを貼って描く試験。値の照合は guest/gltexown・gltexdraw と kikizake (Windows 実機)。

use crate::frame::pen::Figure;
use sake_geom::Size;
use crate::texture::level::At;
use crate::query::Ask;
use crate::command::{Command, Given};
use crate::enable::Cap;
use crate::format::Number;
use crate::frame::draw::{Brush, Paint, Stamp};
use crate::frame::{Bounds, Frame, Plane};
use crate::light::Scales;
use crate::raster::Raster;
use crate::texture::blend::{Blend, Env};
use crate::texture::cloth::{Coords, Quick, Worn};
use crate::texture::cloth::Spot;
use crate::texture::level::{Base, Internal, Looks};
use crate::texture::object::{Object, Params, Shrink, Wrap};
use crate::texture::weave::{Weave, between, nearest};
use crate::texture::tests::Loom;
use crate::texture::upload::tests::{BLUE, RED, SCALED, TWO, level};
use crate::texture::Target;

/// 四つの成分をバイトで持つ、幅の段。横の番号ごとに色が違う。
fn stripes(colors: &[[f32; 4]]) -> Object {
    let mut object = Object::new(Target::Plane);
    let mut image = level(4, [u32::try_from(colors.len()).unwrap(), 1], 0);
    image.put(At { column: 0, row: 0 }, colors, SCALED);
    object.load(0, image);
    object
}

fn set(name: u32, value: u16) -> Params {
    changed(Params::START, name, value)
}

fn changed(mut params: Params, name: u32, value: u16) -> Params {
    params.set(name, Given::One(f32::from(value))).unwrap();
    params
}

#[test]
fn environments_follow_the_table() {
    let scales = Scales::drawn(Number::new(1).unwrap().format());
    let (own, texel) = ([127.5, 255.0, 0.0, 51.0], [0.5, 0.25, 1.0, 0.5]);
    let over = |mode: Blend, base: Base| {
        let mut env = Env::START;
        env.set(Ask { of: 0x2300, name: 0x2201 }, Given::Many([1.0, 0.0, 1.0, 1.0])).unwrap();
        env.mode = mode;
        env.over(base, own, texel, scales)
    };
    let leaves = |mode: Blend, base: Base| {
        let mut env = Env::START;
        env.mode = mode;
        env.leaves(base)
    };
    assert_eq!([leaves(Blend::Decal, Base::Alpha), leaves(Blend::Decal, Base::Rgba), leaves(Blend::Replace, Base::Alpha)], [true, false, false]);
    assert_eq!(over(Blend::Modulate, Base::Rgba), [63.75, 63.75, 0.0, 25.5]);
    assert_eq!(over(Blend::Modulate, Base::Luminance), [63.75, 127.5, 0.0, 51.0]);
    assert_eq!(over(Blend::Modulate, Base::Alpha), [127.5, 255.0, 0.0, 25.5]);
    assert_eq!(over(Blend::Replace, Base::Rgb), [127.5, 63.75, 255.0, 51.0]);
    assert_eq!(over(Blend::Replace, Base::LuminanceAlpha), [127.5; 4]);
    assert_eq!(over(Blend::Decal, Base::Rgba), [127.5, 159.375, 127.5, 51.0]);
    assert_eq!(over(Blend::Decal, Base::Luminance), own);
    assert_eq!(over(Blend::Mix, Base::Rgb), [191.25, 191.25, 255.0, 51.0]);
    assert_eq!(over(Blend::Mix, Base::Rgba), [191.25, 191.25, 255.0, 25.5]);
    assert_eq!(over(Blend::Mix, Base::Intensity), [191.25, 127.5, 127.5, 153.0]);
    assert_eq!(over(Blend::Replace, Base::Index), own);
}

#[test]
fn shrunk_images_come_from_their_levels() {
    let mut object = Object::new(Target::Plane);
    for (at, (side, color)) in [(4, RED), (2, BLUE), (1, [0.0, 1.0, 0.0, 1.0])].into_iter().enumerate() {
        let mut image = level(4, [side, side], 0);
        for row in 0..side {
            image.put(At { column: 0, row }, &[color; 4], SCALED);
        }
        object.load(at, image);
    }
    let color = |shrink: u16, rate: f32| {
        let weave = Weave::new(&object, set(0x2801, shrink)).unwrap();
        assert!(weave.depends_on_rate());
        weave.sample(0.1, 0.1, rate)
    };
    // 一画素に四つの二乗は、二つ目の次の段。
    assert_eq!([1.0, 4.0, 16.0, 1e6].map(|rate| color(0x2700, rate)), [RED, BLUE, [0.0, 1.0, 0.0, 1.0], [0.0, 1.0, 0.0, 1.0]]);
    assert_eq!(color(0x2702, 2.0), [0.5, 0.0, 0.5, 1.0]);
    assert_eq!(color(0x2600, 16.0), RED);
    assert!(!Weave::new(&object, set(0x2801, 0x2601)).unwrap().depends_on_rate());
    let coords = Coords { at: [0.0, 0.0, 1.0], across: [0.25, 0.0, 0.0], up: [0.0, 0.5, 0.0], direct: false };
    assert_eq!(coords.rate([4.0, 4.0]), 4.0);
    assert_eq!(Coords { at: [1.0, 1.0, 0.0], ..coords }.rate([4.0, 4.0]), 0.0);
}

#[test]
fn texels_wrap_at_the_sides() {
    assert_eq!([0.0, 0.3, 0.99, 1.0, 1.3, -0.1, -0.3].map(|at| nearest(at, 4, Wrap::Repeat)), [0, 1, 3, 0, 1, 3, 2]);
    assert_eq!([-1.0, 0.0, 0.3, 1.0, 5.0].map(|at| nearest(at, 4, Wrap::Clamp)), [0, 0, 1, 3, 3]);
    assert_eq!([0.0, 0.25, 1.0].map(|at| between(at, 4, Wrap::Repeat)), [(3, 0, 0.5), (0, 1, 0.5), (3, 0, 0.5)]);
    assert_eq!([-1.0, 0.25, 9.0].map(|at| between(at, 4, Wrap::Clamp)), [(-1, 0, 0.5), (0, 1, 0.5), (3, 4, 0.5)]);
    // 止めた端の外は縁の色。
    let object = stripes(&[RED, BLUE]);
    let mut params = changed(set(0x2802, 0x2900), 0x2803, 0x2900);
    params.set(0x1004, Given::Many([0.0, 1.0, 0.0, 1.0])).unwrap();
    let weave = Weave::new(&object, changed(params, 0x2801, 0x2601)).unwrap();
    assert_eq!(weave.on(weave.first(), true, 0.5, 0.5), [0.5, 0.0, 0.5, 1.0]);
    assert_eq!(weave.on(weave.first(), true, 0.0, 0.5), [0.5, 0.5, 0.0, 1.0]);
    assert_eq!(weave.on(weave.first(), false, 0.9, 0.5), BLUE);
}

#[test]
fn only_whole_chains_are_drawn() {
    let mut object = Object::new(Target::Plane);
    assert!(object.chain(&Params::START).is_none());
    object.load(0, level(4, [4, 2], 0));
    let (plain, whole) = (set(0x2801, 0x2600), Params::START);
    assert_eq!(object.chain(&plain).map(|chain| chain.len()), Some(1));
    assert!(object.chain(&whole).is_none());
    object.load(1, level(4, [2, 1], 0));
    object.load(2, level(3, [1, 1], 0));
    assert!(object.chain(&whole).is_none());
    object.load(2, level(4, [1, 1], 0));
    assert_eq!(object.chain(&whole).map(|chain| chain.len()), Some(3));
    let (weave, looks) = (Weave::new(&object, whole).unwrap(), level(4, [6, 4], 1).looks());
    assert_eq!((weave.first().looks().inner(), weave.params()), ([4, 2], whole));
    assert_eq!((looks.inner(), looks.halved().map(|half| (half.width, half.height)), looks.is_drawn()), ([4, 2], Some((4, 3)), true));
    assert!(Looks { internal: Internal::new(0x80e5, true).unwrap(), ..looks }.is_drawn());
}

#[test]
fn cloths_dress_their_fragments() {
    let mut loom = Loom::new().with(&[Command::TexParameter(TWO, 0x2801, Given::One(9728.0)), Command::TexParameter(TWO, 0x2800, Given::One(9728.0)), Command::TexEnv(0x2300, 0x2200, Given::One(7681.0))]);
    loom.load(0, 4, [2, 1], &[RED, BLUE]);
    assert!(loom.context.cloth(&loom.shared).is_none());
    loom.context.groups.enables.switch(Cap::Texture2d, true);
    let cloth = loom.context.cloth(&loom.shared).unwrap();
    let worn = |coords: [f32; 4], left: Option<f32>| cloth.dressed([0.0; 4], &Worn { coords: Coords::still(coords), left }, Figure::Area, Spot { x: 0, y: 0, height: 1 });
    assert_eq!(worn([0.75, 0.0, 9.0, 1.0], None), [0.0, 0.0, 255.0, 255.0]);
    assert_eq!(worn([1.5, 0.0, 0.0, 2.0], None), [0.0, 0.0, 255.0, 255.0]);
    assert_eq!(worn([0.75, 0.0, 0.0, 0.0], None), [255.0, 0.0, 0.0, 255.0]);
    // 丸い点の座標は、割る数で割らない。
    let halved = [0.75, 0.0, 0.0, 2.0];
    assert_eq!(cloth.dressed([0.0; 4], &Worn { coords: Coords::undivided(halved), left: None }, Figure::Point, Spot { x: 0, y: 0, height: 1 }), [0.0, 0.0, 255.0, 255.0]);
    assert_eq!(worn(halved, None), [255.0, 0.0, 0.0, 255.0]);
    // 黒い霧は、アルファを変えない。
    assert_eq!(worn([0.75, 0.0, 0.0, 1.0], Some(0.5)), [0.0, 0.0, 127.5, 255.0]);
}

#[test]
fn replacing_without_alpha_drops_it_unless_blending() {
    let mut loom = Loom::new().with(&[Command::TexParameter(TWO, 0x2801, Given::One(9728.0)), Command::TexEnv(0x2300, 0x2200, Given::One(7681.0))]);
    loom.load(0, 3, [2, 1], &[RED, BLUE]);
    loom.context.groups.enables.switch(Cap::Texture2d, true);
    let alpha = |loom: &Loom| {
        let cloth = loom.context.cloth(&loom.shared).unwrap();
        let [.., alpha] = cloth.dressed([0.0, 0.0, 0.0, 128.0], &Worn { coords: Coords::still([0.25, 0.0, 0.0, 1.0]), left: None }, Figure::Area, Spot { x: 0, y: 0, height: 1 });
        alpha
    };
    assert_eq!(alpha(&loom), 0.0);
    loom.context.groups.enables.switch(Cap::Blend, true);
    assert_eq!(alpha(&loom), 128.0);
}

#[test]
fn drawn_images_wear_the_raster_coordinates() {
    let mut loom = Loom::new().with(&[Command::TexParameter(TWO, 0x2801, Given::One(9728.0)), Command::TexEnv(0x2300, 0x2200, Given::One(7681.0)), Command::Enable(Cap::Dither.word(), false)]);
    loom.load(0, 4, [2, 1], &[RED, BLUE]);
    loom.context.groups.enables.switch(Cap::Texture2d, true);
    loom.context.groups.current.raster = Raster::at([1.0, 0.0, 0.0], 1.0, 1);
    loom.context.groups.current.raster.coords = [[0.75, 0.0, 0.0, 1.0]; 8];
    let mut frame = Frame::new(loom.context.format, Size { width: 4, height: 1 });
    let stamp = Stamp::new([1.0, 0.0], [1.0, 1.0], false, Bounds { left: 0, right: 4, bottom: 0, top: 1 });
    Brush::new(&mut frame, &loom.context.groups, loom.context.cloths(&loom.shared)).row(&stamp, 0, &[Paint::Color([1.0; 4])], 0..1);
    let drawn: Vec<_> = frame.line(Plane::Front, 0).iter().map(|raw| raw & 0x00ff_ffff).collect();
    assert_eq!(drawn, [0, 0xff, 0, 0]);
}

#[test]
fn quick_spans_multiply_bytes() {
    let times = |smooth: bool, color: f32| Quick::Times { smooth }.channel(color, 255);
    assert_eq!([times(false, 255.0), times(false, 0.0), times(true, 127.999), times(false, 127.999)], [254, 0, 127, 126]);
    assert_eq!([Quick::Whole.channel(0.0, 255), Quick::Copy.channel(0.0, 255)], [254, 255]);
    let format = Number::new(1).unwrap().format();
    let mut loom = Loom::new().with(&[Command::TexParameter(TWO, 0x2801, Given::One(9728.0)), Command::TexParameter(TWO, 0x2800, Given::One(9728.0))]);
    loom.load(0, 3, [2, 1], &[RED, BLUE]);
    loom.context.groups.enables.switch(Cap::Texture2d, true);
    let quick = |loom: &Loom| loom.context.cloth(&loom.shared).unwrap().quick(format, &loom.context.groups);
    assert_eq!(quick(&loom), Some(Quick::Times { smooth: true }));
    let bytes = loom.context.cloth(&loom.shared).unwrap().rushed(Quick::Copy, [0.0; 4], &Coords::still([0.75, 0.0, 0.0, 1.0]));
    assert_eq!(bytes, [0, 0, 255, 255]);
    loom.apply(&Command::TexEnv(0x2300, 0x2200, Given::One(7681.0))).unwrap();
    assert_eq!(quick(&loom), Some(Quick::Whole));
    loom.context.groups.enables.switch(Cap::Dither, false);
    assert_eq!(quick(&loom), Some(Quick::Copy));
    loom.context.groups.enables.switch(Cap::AlphaTest, true);
    assert_eq!(quick(&loom), None);
}

#[test]
fn values_reach_other_contexts_when_drawn() {
    let (mut loom, mut other) = Loom::watched();
    // 段の揃ったテクスチャを貼って描き始めるまで、他の文脈には見えない。
    let begin = |loom: &mut Loom| {
        loom.apply(&Command::Enable(0xde1, true)).unwrap();
        loom.apply(&Command::Begin(0)).unwrap();
        loom.context.end().unwrap();
    };
    begin(&mut loom);
    assert_eq!(loom.seen(&mut other), Params::START);
    loom.apply(&Command::TexParameter(TWO, 0x2801, Given::One(9728.0))).unwrap();
    loom.load(0, 4, [1, 1], &[RED]);
    assert_eq!(loom.seen(&mut other), Params::START);
    begin(&mut loom);
    assert_eq!(loom.seen(&mut other), Params { shrink: Shrink::Nearest, ..set(0x2800, 0x2600) });
}

#[test]
fn a_second_cloth_goes_over_the_first() {
    let mut loom = Loom::new().with(&[Command::ActiveTexture(0x84c1), Command::TexParameter(TWO, 0x2801, Given::One(9728.0))]);
    loom.load(0, 4, [2, 1], &[RED, BLUE]);
    loom.context.apply(&mut loom.shared, &Command::Enable(0xde1, true)).unwrap();
    // 貼るものは、単位の番号の順に並ぶ。
    let units = |loom: &Loom| loom.context.cloths(&loom.shared).iter().map(|cloth| cloth.unit).collect::<Vec<_>>();
    assert_eq!(units(&loom), [1]);
    loom.apply(&Command::ActiveTexture(0x84c7)).unwrap();
    loom.load(0, 4, [2, 1], &[BLUE, RED]);
    loom.apply(&Command::TexParameter(TWO, 0x2801, Given::One(9728.0))).unwrap();
    loom.apply(&Command::Enable(0xde1, true)).unwrap();
    assert_eq!(units(&loom), [1, 7]);
}
