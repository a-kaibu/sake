//! テクスチャの試験。

use crate::command::{Command, Given};
use crate::context::Context;
use crate::enable::Cap;
use crate::error::GlError;
use crate::format::Number;
use crate::matrix::Matrix;
use crate::texture::blend::Env;
use crate::texture::coords::{GenChange, Gens, Source};
use crate::value::Value;

#[test]
fn environments_are_read_back() {
    let mut env = Env::START;
    assert_eq!(env.get(0x2300, 0x2200), Ok(vec![Value::Int(0x2100)]));
    env.set(0x2300, 0x2200, Given::One(f32::from(0x2101u16))).unwrap();
    env.set(0x2300, 0x2201, Given::Many([2.0, -1.0, 1.0, 0.0])).unwrap();
    assert_eq!(env.get(0x2300, 0x2200), Ok(vec![Value::Int(0x2101)]));
    let color: Vec<_> = env.get(0x2300, 0x2201).unwrap().into_iter().map(Value::float).collect();
    assert_eq!(color, [1.0, 0.0, 1.0, 0.0]);
    let before = env;
    for (target, name, value) in [(0x2301, 0x2200, Given::One(8448.0)), (0x2300, 0x2202, Given::One(8448.0)), (0x2300, 0x2200, Given::One(1.0)), (0x2300, 0x2201, Given::One(1.0))] {
        assert_eq!(env.set(target, name, value), Err(GlError::InvalidEnum));
    }
    assert_eq!((env, env.get(0x2301, 0x2200)), (before, Err(GlError::InvalidEnum)));
}

#[test]
fn coordinates_are_generated() {
    let mut gens = Gens::START;
    let twice = Matrix::IDENTITY.scaled(2.0, 2.0, 2.0);
    let source = Source { place: [1.0, 2.0, 3.0, 1.0], eye: [0.0, 0.0, -2.0, 1.0], normal: [0.0, 0.0, 1.0] };
    let held = [9.0; 4];
    // 目の座標の面でない値に混ざれば、答えが NaN になる行列。
    let spoiled = Matrix([[f32::NAN; 4]; 4]);
    assert_eq!(gens.made(held, [false; 4], &source), held);
    assert_eq!(gens.made(held, [true, true, false, false], &source), [0.0, 0.0, 9.0, 9.0]);
    gens.set(GenChange::new(0x2000, 0x2500, Given::One(9217.0)).unwrap().seen(|| spoiled));
    gens.set(GenChange::new(0x2000, 0x2501, Given::Many([1.0, 1.0, 1.0, 1.0])).unwrap().seen(|| spoiled));
    gens.set(GenChange::new(0x2001, 0x2502, Given::Many([0.0, 0.0, 1.0, 1.0])).unwrap().seen(|| twice));
    assert_eq!(gens.made(held, [true, true, false, false], &source), [7.0, -3.0, 9.0, 9.0]);
    // 正面を向いた面の、球の絵の中央。
    gens.set(GenChange::new(0x2000, 0x2500, Given::One(9218.0)).unwrap().seen(|| spoiled));
    gens.set(GenChange::new(0x2001, 0x2500, Given::One(9218.0)).unwrap().seen(|| spoiled));
    assert_eq!(gens.made(held, [true, true, false, false], &source), [0.5, 0.5, 9.0, 9.0]);
    assert_eq!(gens.get(0x2001, 0x2502), Ok([0.0, 0.0, 2.0, 1.0].map(Value::Float).to_vec()));
    assert_eq!((gens.get(0x2000, 0x2500), gens.get(0x2000, 0x2501)), (Ok(vec![Value::Int(0x2402)]), Ok([1.0; 4].map(Value::Float).to_vec())));
    for (axis, name, value) in [(0x1fff, 0x2500, Given::One(9217.0)), (0x2000, 0x2503, Given::One(9217.0)), (0x2002, 0x2500, Given::One(9218.0)), (0x2000, 0x2501, Given::One(1.0))] {
        assert_eq!(GenChange::new(axis, name, value), Err(GlError::InvalidEnum));
    }
}

#[test]
fn raster_positions_take_generated_coordinates() {
    let mut context = Context::new(Number::new(1).unwrap().format(), 8, 8);
    for command in [
        Command::TexCoord([1.0, 2.0, 3.0, 4.0]), Command::Enable(Cap::TextureGenT.word(), true), Command::TexGen(0x2001, 0x2500, Given::One(9217.0)), Command::TexGen(0x2001, 0x2501, Given::Many([4.0, 0.0, 0.0, 1.0])),
        Command::MatrixMode(0x1702), Command::Scale([2.0, 0.5, 1.0]),
    ] {
        context.apply(&command).unwrap();
    }
    context.move_raster([0.5, 0.0, 0.0, 1.0], 8);
    assert_eq!(context.groups.current.raster.coords, [2.0, 1.5, 3.0, 4.0]);
}
