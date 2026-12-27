//! 決まった入力と性質で確かめる。

use sake_geom::Size;
use crate::shared::Shared;
use super::{GlString, Look};
use crate::command::{Command, Given};
use crate::context::Context;
use crate::error::GlError;
use crate::format::Number;
use crate::maps::MapName;
use crate::pixel::{Amount, StoreValue};
use super::Ask;
use crate::raster::Raster;
use crate::value::Value;

const LOOK: Look = Look { height: 121, bits: [8; 3] };

fn context(format: u32) -> Context {
    Context::new(Number::new(format).unwrap().format(), Size { width: 184, height: 121 })
}

fn integers(context: &Context, name: u32) -> Vec<i32> {
    context.get(name, LOOK).unwrap().into_iter().map(Value::integer).collect()
}

#[test]
fn the_raster_position_is_read_back() {
    for (number, color, index) in [(1, vec![Value::Color(0.5), Value::Color(0.25), Value::Color(1.0), Value::Color(0.0)], 1.0), (9, vec![Value::Float(1.0); 4], 0.5)] {
        let mut context = Context::new(Number::new(number).unwrap().format(), Size { width: 4, height: 4 });
        let mut raster = Raster::at([1.0, 2.0, 3.0], 4.0, 4);
        (raster.valid, raster.color, raster.eye) = (false, [0.5, 0.25, 1.0, 0.0], 5.0);
        context.groups.current.raster = raster;
        assert_eq!(context.get(0xb04, LOOK), Ok(color));
        assert_eq!(context.get(0xb05, LOOK), Ok(vec![Value::Float(index)]));
        assert_eq!(context.get(0xb07, Look { height: 3, ..LOOK }), Ok([1.0, 1.0, 3.0, 4.0].map(Value::Float).to_vec()));
        assert_eq!([context.get(0xb08, LOOK), context.get(0xb09, LOOK)], [Ok(vec![Value::Bool(false)]), Ok(vec![Value::Float(5.0)])]);
        context.maps.set(MapName::AlphaToAlpha, &[0.5f32; 3]);
        assert_eq!([context.get(0xcb0, LOOK), context.get(0xcb9, LOOK), context.get(0xcba, LOOK)], [Ok(vec![Value::Int(1)]), Ok(vec![Value::Int(3)]), Err(GlError::InvalidEnum)]);
    }
}

#[test]
fn the_first_values_are_the_measured_ones() {
    let window = context(1);
    assert_eq!(integers(&window, 0xba2), [0, 0, 184, 121]);
    assert_eq!(integers(&window, 0xd3a), [16384, 16384]);
    assert_eq!([0xd31, 0xd35, 0xd36, 0xd38, 0xd50, 0xd51, 0xd52, 0xd55, 0xd57].map(|name| integers(&window, name)), [[8], [16], [32], [10], [3], [8], [8], [0], [8]]);
    assert_eq!(integers(&window, 0xb00), [2_147_482_496; 4]);
    assert_eq!([0xc30, 0xc31, 0xc32].map(|name| window.get(name, LOOK).unwrap()), [[Value::Bool(false)], [Value::Bool(true)], [Value::Bool(false)]]);
    assert_eq!(window.get(0xb71, LOOK).unwrap(), [Value::Bool(false)]);
}

#[test]
fn changed_values_are_read_back() {
    let mut now = context(1);
    let start = now.clone();
    now.unpack.set(StoreValue::RowLength, Amount::integer(7)).unwrap();
    now.pack.set(StoreValue::Alignment, Amount::integer(1)).unwrap();
    now.groups.list_base = 9;
    now.new_list(crate::list::Asked { name: 6, making: 0x1301 }).unwrap();
    for (name, value) in [(0xb30, 0x1301), (0xb32, 9), (0xb33, 6)] {
        assert_eq!(now.get(name, LOOK), Ok(vec![Value::Int(value)]));
    }
    for command in [
        Command::Scissor([-1, 2, 3, 4]), Command::Hint(0xc54, 0x1102), Command::PolygonOffset([2.0, 3.0]), Command::PixelTransfer(0xd1c, 0.5), Command::PixelZoom([1.0, -1.0]), Command::BlendFunc(0x302, 0x303),
        Command::Enable(0xbe2, true), Command::Fog(0xb66, Given::Many([0.5; 4])), Command::MatrixMode(0x1701), Command::PushMatrix, Command::PushAttrib(1), Command::ColorMask([0, 5, 1, 0]),
    ] {
        now.apply(&mut Shared::default(), &command).unwrap();
    }
    let expected: [(u32, &[i32]); 14] = [
        (0xcf2, &[7]), (0xd05, &[1]), (0xcf5, &[4]), (0xc10, &[-1, 2, 3, 4]), (0xc54, &[0x1102]), (0x8038, &[2]), (0x2a00, &[3]), (0xd17, &[-1]), (0xbe0, &[0x303]), (0xbe1, &[0x302]), (0xba4, &[2]), (0xbb0, &[1]),
        (0xc23, &[0, 5, 1, 0]), (0xba0, &[0x1701]),
    ];
    for (name, values) in expected {
        assert_eq!(integers(&now, name), values, "{name:#x}");
    }
    assert_eq!((now.enabled(0xbe2), start.enabled(0xbe2)), (Ok(true), Ok(false)));
    assert_eq!(now.get(0xba7, LOOK).unwrap().len(), 16);
    let changed = (0xb00..0xe00).filter(|name| now.get(*name, LOOK) != start.get(*name, LOOK)).count();
    assert_eq!(changed, 17);
}

#[test]
fn lights_and_materials_are_read_back() {
    let mut now = context(1);
    now.apply(&mut Shared::default(), &Command::Light(0x4002, 0x1203, Given::Many([1.0, 2.5, 3.0, 1.0]))).unwrap();
    assert_eq!(now.light(Ask { of: 0x4002, name: 0x1203 }).unwrap().into_iter().map(Value::integer).collect::<Vec<_>>(), [1, 3, 3, 1]);
    assert_eq!((0x1200..=0x1209).map(|name| now.light(Ask { of: 0x4000, name }).unwrap().len()).collect::<Vec<_>>(), [4, 4, 4, 4, 3, 1, 1, 1, 1, 1]);
    now.apply(&mut Shared::default(), &Command::Material(0x405, 0x1601, Given::One(9.0))).unwrap();
    assert_eq!([0x404, 0x405].map(|face| now.material(Ask { of: face, name: 0x1601 }).unwrap()), [[Value::Float(0.0)], [Value::Float(9.0)]]);
    assert_eq!([0x1200, 0x1201, 0x1202, 0x1600, 0x1603].map(|name| now.material(Ask { of: 0x404, name }).unwrap().len()), [4, 4, 4, 4, 3]);
}

#[test]
fn planes_are_read_in_eye_space() {
    let mut now = context(1);
    now.apply(&mut Shared::default(), &Command::MultMatrix(crate::matrix::Matrix::translation(1.0, 2.0, 3.0))).unwrap();
    now.apply(&mut Shared::default(), &Command::ClipPlane(0x3001, [1.0, 0.0, 0.0, 5.0])).unwrap();
    assert_eq!(now.plane(0x3001).unwrap().into_iter().map(Value::double).collect::<Vec<_>>(), [1.0, 0.0, 0.0, 4.0]);
}

#[test]
fn reading_fails_as_measured() {
    let mut now = context(1);
    assert_eq!([0, 0xaff, 0xe00].map(|name| now.get(name, LOOK)), [const { Err(GlError::InvalidEnum) }; 3]);
    assert_eq!([0x8073, 0x8074, 0x8079, 0x807a].map(|cap| now.enabled(cap)), [Err(GlError::InvalidEnum), Ok(false), Ok(false), Err(GlError::InvalidEnum)]);
    assert_eq!([now.light(Ask { of: 0x4008, name: 0x1200 }), now.light(Ask { of: 0x4000, name: 0x120a }), now.material(Ask { of: 0x408, name: 0x1200 }), now.material(Ask { of: 0x404, name: 0x1602 })], [const { Err(GlError::InvalidEnum) }; 4]);
    now.apply(&mut Shared::default(), &Command::Begin(0)).unwrap();
    assert_eq!([now.get(0xb00, LOOK), now.light(Ask { of: 0x4000, name: 0x1200 }), now.material(Ask { of: 0x404, name: 0x1200 })], [const { Err(GlError::InvalidOperation) }; 3]);
    assert_eq!(now.enabled(0xbd0), Err(GlError::InvalidOperation));
    assert_eq!((now.plane(0x3000), Context::text(0x1f00), now.ask_error()), (Err(GlError::InvalidOperation), Ok(GlString::Vendor), Some(GlError::InvalidOperation)));
    now.end().unwrap();
    assert_eq!((now.plane(0x3006), Context::text(0x1f04), now.ask_error(), now.ask_error()), (Err(GlError::InvalidEnum), Err(GlError::InvalidEnum), Some(GlError::InvalidOperation), None));
}
