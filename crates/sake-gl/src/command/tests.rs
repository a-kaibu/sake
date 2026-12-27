//! 決まった入力と性質で確かめる。


use proptest::prelude::*;

use crate::component::Component;
use crate::shared::Shared;
use crate::light::Glow;
use super::layout::Shape;
use super::{Command, Given};

use crate::context::tests::context;
use crate::error::GlError;

use crate::matrix::{Matrix, Planes};
use crate::names::{Compare, Face, PolygonMode, Primitive};


const NOTHING: Planes = Planes { left: 0.0, right: 0.0, bottom: 0.0, top: 1.0, near: 1.0, far: 2.0 };

#[test]
fn missing_coords_are_filled() {
    assert_eq!(Command::multi_tex_coord(0x84c1, &[5.0]), Command::MultiTexCoord(0x84c1, [5.0, 0.0, 0.0, 1.0]));
    assert!(Command::TexEnv(0x2300, 0x2200, Given::One(260.0)).is_modern());
    assert!(!Command::TexEnv(0x2300, 0x2200, Given::One(8448.0)).is_modern());
    assert!(!Command::Flush.is_modern());
    assert!(Command::DrawBuffer(0x8ce0).is_modern() && Command::ReadBuffer(0x8ce0).is_modern() && !Command::DrawBuffer(0x405).is_modern());
}

proptest! {
    /// 足りない成分は (0, 0, 0, 1) のもの。
    #[test]
    fn missing_attribute_parts_are_filled(values in proptest::collection::vec(-4.0_f32..4.0, 0..6), index in any::<u32>()) {
        let Command::VertexAttrib(at, held) = Command::vertex_attribute(index, &values) else { panic!("属性の呼び出し") };
        prop_assert_eq!(at, index);
        for (slot, value) in held.iter().enumerate() {
            prop_assert_eq!(*value, values.get(slot).copied().unwrap_or(if slot == 3 { 1.0 } else { 0.0 }));
        }
    }
}

#[test]
fn unknown_words_change_nothing() {
    const FOUR: Given = Given::Many([1.0; 4]);
    let enums = [
        Command::Begin(10), Command::Enable(0x8074, true), Command::Hint(0xc55, 0x1100), Command::Hint(0xc50, 0x1103), Command::MatrixMode(0x1703),
        Command::CullFace(0x406), Command::FrontFace(0x902), Command::PolygonMode(0x404, 0x1b03), Command::PolygonMode(0x407, 0x1b00), Command::ShadeModel(0),
        Command::AlphaFunc(0x208, 0.5), Command::BlendFunc(0x300, 1), Command::BlendFunc(1, 0x308), Command::LogicOp(0x1510), Command::DepthFunc(0),
        Command::StencilFunc(0x1ff, 3, 3), Command::StencilOp([0, 0, 1]), Command::Light(0x4008, 0x1200, FOUR), Command::Light(0x3fff, 0x1200, FOUR), Command::Light(0x4000, 0x120a, FOUR),
        Command::LightModel(0xb54, FOUR), Command::Material(0x406, 0x1200, FOUR), Command::Material(0x404, 0x1604, FOUR), Command::ColorMaterial(0x404, 0x1601), Command::Fog(0xb67, FOUR),
        Command::PixelTransfer(0xd16, 1.0),
    ];
    let values = [
        Command::Ortho(NOTHING), Command::Frustum(NOTHING), Command::Viewport([0, 0, -1, 1]), Command::Scissor([0, 0, 1, -1]), Command::LineWidth(0.0), Command::PointSize(-1.0),
        Command::Light(0x4000, 0x1205, Given::One(129.0)), Command::Material(0x404, 0x1601, Given::One(-1.0)), Command::Fog(0xb62, Given::One(-1.0)),
    ];
    let others = [(Command::PopMatrix, GlError::StackUnderflow), (Command::PopAttrib, GlError::StackUnderflow)];
    let all = enums.map(|command| (command, GlError::InvalidEnum)).into_iter().chain(values.map(|command| (command, GlError::InvalidValue))).chain(others);
    for (command, error) in all {
        let mut now = context();
        assert_eq!(now.apply(&mut Shared::default(), &command), Err(error), "{command:?}");
        assert_eq!(now, context(), "{command:?}");
        now.run(&mut Shared::default(), &command);
        assert_eq!(now.ask_error(), Some(error));
    }
}

#[test]
fn vectors_have_the_length_of_their_name() {
    let shapes = |of: fn(u32) -> Shape, names: core::ops::RangeInclusive<u32>| names.map(of).collect::<Vec<_>>();
    assert_eq!(shapes(Shape::of_light, 0x1200..=0x120a), [&[Shape::Color; 3][..], &[Shape::Four, Shape::Three], &[Shape::One; 5], &[Shape::Unknown]].concat());
    assert_eq!(shapes(Shape::of_material, 0x1600..=0x1604), [Shape::Color, Shape::One, Shape::Color, Shape::Three, Shape::Unknown]);
    assert_eq!(shapes(Shape::of_scene, 0xb51..=0xb54), [Shape::One, Shape::One, Shape::Color, Shape::Unknown]);
    assert_eq!(shapes(Shape::of_env, 0x21ff..=0x2202), [Shape::Unknown, Shape::One, Shape::Color, Shape::Unknown]);
    assert_eq!(shapes(Shape::of_gen, 0x24ff..=0x2503), [Shape::Unknown, Shape::One, Shape::Four, Shape::Four, Shape::Unknown]);
    assert_eq!([0x1004, 0x2800, 0x2801, 0x2802, 0x2803, 0x8066, 0x8067].map(Shape::of_texture), [Shape::Color, Shape::One, Shape::One, Shape::One, Shape::One, Shape::Part, Shape::Unknown]);
    assert_eq!([Shape::Part, Shape::One].map(|shape| shape.number(i32::MAX)), [i32::MAX.color(), 2_147_483_648.0]);
    assert_eq!(shapes(Shape::of_fog, 0xb61..=0xb67), [&[Shape::One; 5][..], &[Shape::Color, Shape::Unknown]].concat());
}

#[test]
fn vector_names_need_a_vector() {
    let mut now = context();
    for name in 0x1200..=0x1204 {
        assert_eq!(now.apply(&mut Shared::default(), &Command::Light(0x4001, name, Given::One(1.0))), Err(GlError::InvalidEnum));
        now.apply(&mut Shared::default(), &Command::Light(0x4001, name, Given::Many([0.0, 0.0, 2.0, 1.0]))).unwrap();
    }
    now.apply(&mut Shared::default(), &Command::Light(0x4001, 0x1206, Given::Many([45.0, 9.0, 9.0, 9.0]))).unwrap();
    let light = now.groups.lighting.lights[1];
    assert_eq!((light.ambient, light.diffuse, light.specular, light.position), (Glow::new([0.0, 0.0, 2.0, 1.0]), Glow::new([0.0, 0.0, 2.0, 1.0]), Glow::new([0.0, 0.0, 2.0, 1.0]), [0.0, 0.0, 2.0, 1.0]));
    assert_eq!((light.direction, light.cutoff), ([0.0, 0.0, 2.0], 45.0));
    for name in [0x1200, 0x1602, 0x1603] {
        assert_eq!(now.apply(&mut Shared::default(), &Command::Material(0x405, name, Given::One(1.0))), Err(GlError::InvalidEnum));
        now.apply(&mut Shared::default(), &Command::Material(0x405, name, Given::Many([4.0, 3.0, 2.0, 1.0]))).unwrap();
    }
    let [front, back] = now.groups.lighting.materials;
    assert_eq!(front, context().groups.lighting.materials[0]);
    assert_eq!((back.ambient, back.diffuse, back.indexes), ([4.0, 3.0, 2.0, 1.0], [4.0, 3.0, 2.0, 1.0], [4.0, 3.0, 2.0]));
    assert_eq!([Command::Fog(0xb66, Given::One(1.0)), Command::LightModel(0xb53, Given::One(1.0))].map(|command| now.apply(&mut Shared::default(), &command)), [Err(GlError::InvalidEnum); 2]);
    now.apply(&mut Shared::default(), &Command::LightModel(0xb52, Given::One(1.0))).unwrap();
    assert!(now.groups.lighting.two_sided && !now.groups.lighting.local_viewer);
}

#[test]
fn values_are_held_to_their_ranges() {
    let mut now = context();
    for command in [
        Command::ClearColor([2.0, -1.0, 0.5, 1.0]), Command::ClearAccum([2.0, -2.0, 0.5, 0.0]), Command::ClearDepth(3.0), Command::DepthRange([-1.0, 0.25]), Command::ClearStencil(-1),
        Command::StencilFunc(0x203, 300, 0x1ff), Command::StencilMask(0x10f), Command::AlphaFunc(0x204, 7.0), Command::LineStipple(0, 0xAAAA), Command::LineWidth(0.25), Command::Viewport([-5, 6, 20000, 7]),
        Command::PolygonMode(0x405, 0x1b01), Command::Scale([2.0, 1.0, 1.0]),
    ] {
        now.apply(&mut Shared::default(), &command).unwrap();
    }
    let groups = &now.groups;
    assert_eq!((groups.color.clear, groups.clear_accum), ([1.0, 0.0, 0.5, 1.0], [1.0, -1.0, 0.5, 0.0]));
    assert_eq!((groups.depth.clear, groups.viewport.depth, groups.stencil.clear), (1.0, [0.0, 0.25], 0xff));
    assert_eq!((groups.stencil.compare, groups.stencil.reference, groups.stencil.mask, groups.stencil.write), (Compare::Lequal, 255, 0xff, 0xf));
    assert_eq!((groups.color.alpha, groups.line.factor, groups.line.pattern, groups.line.width), ((Compare::Greater, 1.0), 1, 0xAAAA, 0.25));
    assert_eq!((groups.viewport.area.x, groups.viewport.area.width, groups.viewport.area.height), (-5, 16384, 7));
    assert_eq!(groups.polygon.modes, [PolygonMode::Fill, PolygonMode::Line]);
    assert_eq!(now.matrices.modelview.top(), Matrix::IDENTITY.scaled(2.0, 1.0, 1.0));
    now.apply(&mut Shared::default(), &Command::LineStipple(999, 1)).unwrap();
    assert_eq!(now.groups.line.factor, 255);
}

#[test]
fn only_vertex_values_change_between_begin_and_end() {
    let mut now = context();
    now.apply(&mut Shared::default(), &Command::Begin(9)).unwrap();
    assert_eq!(now.drawing, Some(Primitive::Polygon));
    for command in [Command::Begin(0), Command::PushMatrix, Command::PushAttrib(0), Command::Light(0x4000, 0x1205, Given::One(1.0))] {
        assert_eq!(now.apply(&mut Shared::default(), &command), Err(GlError::InvalidOperation));
    }
    for command in [Command::Flush, Command::Color([0.5; 4]), Command::Normal([0.0; 3]), Command::Index(4.0), Command::Edge(0), Command::Material(0x404, 0x1601, Given::One(3.0))] {
        now.apply(&mut Shared::default(), &command).unwrap();
    }
    now.end().unwrap();
    assert_eq!((now.drawing, now.groups.current.index, now.groups.current.edge), (None, 4.0, 0));
}

#[test]
fn the_current_color_drives_the_material() {
    let mut now = context();
    now.apply(&mut Shared::default(), &Command::ColorMaterial(0x404, 0x1202)).unwrap();
    now.apply(&mut Shared::default(), &Command::Color([0.5, 0.25, 0.125, 1.0])).unwrap();
    assert_eq!(now.groups.lighting.materials, context().groups.lighting.materials);
    now.apply(&mut Shared::default(), &Command::Enable(0xb57, true)).unwrap();
    assert_eq!(now.groups.lighting.tracking.0, Face::Front);
    assert_eq!(now.groups.lighting.materials[0].specular, [0.5, 0.25, 0.125, 1.0]);
    now.apply(&mut Shared::default(), &Command::Color([1.0; 4])).unwrap();
    assert_eq!(now.groups.lighting.materials.map(|material| material.specular), [[1.0; 4], [0.0, 0.0, 0.0, 1.0]]);
}
