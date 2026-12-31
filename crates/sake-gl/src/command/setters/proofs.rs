//! 値を置く呼び出し ([`crate::context::Context::apply`]) の Kani の証明。

use crate::command::proofs::{DOUBLE, SINGLE, done, fresh, made, within};
use super::*;
use crate::command::layout::Shape;
use crate::command::Given;
use crate::format::Buffers;
use crate::matrix::Matrix;
use crate::names::Primitive;
use crate::pixel::{Amount, Store};
use crate::query::{Ask, Look};

/// 面を消す値とマスクは、いつも受け付けて、決めた範囲とビットにして残す。
#[kani::proof]
#[kani::unwind(33)]
fn gl_command_buffers() {
    let (value, mask): (u32, [u8; 4]) = kani::any();
    let (context, answer) = done(&Command::ClearStencil(value.cast_signed()));
    assert!(answer == Ok(()) && u32::from(context.groups.stencil.clear) == value & 0xff);
    let (context, answer) = done(&Command::StencilMask(value));
    assert!(answer == Ok(()) && u32::from(context.groups.stencil.write) == value & 0xff);
    let (context, answer) = done(&Command::IndexMask(value));
    assert!(answer == Ok(()) && context.groups.color.index_mask == value & 0xff);
    let (context, answer) = done(&Command::ColorMask(mask));
    assert!(answer == Ok(()) && context.groups.color.mask == mask);
    let [write, ..] = mask;
    let (context, answer) = done(&Command::DepthMask(write));
    assert!(answer == Ok(()) && context.groups.depth.write == write);

    let color: [f32; 4] = kani::any();
    let (context, answer) = done(&Command::ClearColor(color));
    assert!(answer == Ok(()) && context.groups.color.clear.into_iter().zip(color).all(|(held, given)| within(held, given, 0.0, 1.0)));
    let (context, answer) = done(&Command::ClearAccum(color));
    assert!(answer == Ok(()) && context.groups.clear_accum.into_iter().zip(color).all(|(held, given)| within(held, given, -1.0, 1.0)));
    let [index, ..] = color;
    let (context, answer) = done(&Command::ClearIndex(index));
    let held = context.groups.color.clear_index;
    assert!(answer == Ok(()) && (0.0..256.0).contains(&held));
    assert!(!(0.0..256.0).contains(&index) || held <= index && index - held < 0.0625);

    let (near, far): (f64, f64) = kani::any();
    let (context, answer) = done(&Command::ClearDepth(near));
    let held = context.groups.depth.clear;
    assert!(answer == Ok(()) && (near.is_nan() || (0.0..=1.0).contains(&held) && (held == near || !(0.0..=1.0).contains(&near))));
    let (context, answer) = done(&Command::DepthRange([near, far]));
    assert!(answer == Ok(()) && context.groups.viewport.depth.into_iter().zip([near, far]).all(|(held, given)| given.is_nan() || (0.0..=1.0).contains(&held)));
}

/// 今の値は渡されたビットのまま、glBegin と glEnd の間でも変わる。
#[kani::proof]
#[kani::unwind(33)]
fn gl_command_current() {
    let (word, color, edge): (u32, [f32; 4], u8) = kani::any();
    let mut context = fresh();
    if kani::any() {
        assert!(context.apply(&mut Shared::default(), &Command::Begin(word)).is_ok() == context.drawing.is_some());
    }
    let [x, y, z, w] = color;
    assert!(context.apply(&mut Shared::default(), &Command::Color(color)) == Ok(()));
    assert!(context.apply(&mut Shared::default(), &Command::Normal([x, y, z])) == Ok(()));
    assert!(context.apply(&mut Shared::default(), &Command::TexCoord(color)) == Ok(()));
    assert!(context.apply(&mut Shared::default(), &Command::Index(w)) == Ok(()));
    assert!(context.apply(&mut Shared::default(), &Command::Edge(edge)) == Ok(()));
    let current = context.groups.current;
    assert!(current.color.map(f32::to_bits) == color.map(f32::to_bits));
    assert!(current.coords[0].map(f32::to_bits) == color.map(f32::to_bits));
    assert!(current.normal.map(f32::to_bits) == [x, y, z].map(f32::to_bits));
    assert!(current.index.to_bits() == w.to_bits() && current.edge == edge);
    let (pair, answer) = done(&Command::PolygonOffset([x, y]));
    assert!(answer == Ok(()) && [pair.groups.polygon.offset_factor, pair.groups.polygon.offset_units].map(f32::to_bits) == [x, y].map(f32::to_bits));
    let (pair, answer) = done(&Command::PixelZoom([x, y]));
    assert!(answer == Ok(()) && pair.groups.transfer.zoom.map(f32::to_bits) == [x, y].map(f32::to_bits));
}

/// glBegin と glEnd の間は、今の値と材質の他の呼び出しを GL_INVALID_OPERATION で断り、読む呼び出しも断る。
#[kani::proof]
#[kani::unwind(33)]
fn gl_command_between() {
    let (word, other, value): (u32, u32, f32) = kani::any();
    let mut context = fresh();
    assert!(context.end().is_err());
    context.drawing = Some(Primitive::Points);
    let answer = |context: &mut Context, command: Command| context.apply(&mut Shared::default(), &command) == Err(GlError::InvalidOperation);
    assert!(answer(&mut context, Command::Begin(other)));
    assert!(answer(&mut context, Command::Enable(other, true)));
    assert!(answer(&mut context, Command::LoadIdentity));
    assert!(answer(&mut context, Command::LoadMatrix(Matrix([[value; 4]; 4]))));
    assert!(answer(&mut context, Command::MultMatrix(Matrix([[value; 4]; 4]))));
    assert!(answer(&mut context, Command::Scale([value; 3])));
    assert!(answer(&mut context, Command::PushMatrix));
    assert!(answer(&mut context, Command::PopMatrix));
    assert!(answer(&mut context, Command::PushAttrib(other)));
    assert!(answer(&mut context, Command::PopAttrib));
    assert!(answer(&mut context, Command::Light(word, other, Given::One(value))));
    assert!(answer(&mut context, Command::Fog(other, Given::One(value))));
    assert!(answer(&mut context, Command::ClipPlane(other, [0.0; 4])));
    assert!(context.enabled(other) == Err(GlError::InvalidOperation));
    assert!(context.get(other, Look { height: 4, bits: [8; 3] }) == Err(GlError::InvalidOperation));
    assert!(context.light(Ask { of: word, name: other }) == Err(GlError::InvalidOperation));
    assert!(context.material(Ask { of: word, name: other }) == Err(GlError::InvalidOperation));
    assert!(context.plane(other) == Err(GlError::InvalidOperation));
    assert!(context.apply(&mut Shared::default(), &Command::Flush) == Ok(()));
    assert!(context.end().is_ok());
    assert!(context.drawing.is_none());
}

/// 画像の並びと変え方と、描く面と読む面。
#[kani::proof]
#[kani::unwind(33)]
fn gl_command_pixels() {
    let (word, size, value): (u32, i32, f32) = kani::any();
    let (context, answer) = done(&Command::PixelStore(word, Amount::integer(size)));
    let (at, unpack) = (word & 0xf, word & !0xf == 0xcf0);
    let allowed = matches!(word, 0xcf0..=0xcf5 | 0xd00..=0xd05);
    let fits = match at {
        0 | 1 => true,
        5 => matches!(size, 1 | 2 | 4 | 8),
        _ => size >= 0,
    };
    assert!(answer == if !allowed { Err(GlError::InvalidEnum) } else if fits { Ok(()) } else { Err(GlError::InvalidValue) });
    let (set, other) = if unpack { (context.unpack, context.pack) } else { (context.pack, context.unpack) };
    assert!(other == Store::START && (answer.is_ok() || set == Store::START));
    let held = match at {
        0 => u32::from(set.swap),
        1 => u32::from(set.lsb_first),
        2 => set.row_length,
        3 => set.skip_rows,
        4 => set.skip_pixels,
        _ => set.alignment.bytes(),
    };
    assert!(answer.is_err() || held == if at < 2 { u32::from(size != 0) } else { size.unsigned_abs() });
    let single = Amount::single(value);
    assert!(!(value.abs() < 1.0) || !single.truth);

    let (context, answer) = done(&Command::PixelTransfer(word, value));
    assert!(answer == if matches!(word, 0xd10..=0xd15 | 0xd18..=0xd1f) { Ok(()) } else { Err(GlError::InvalidEnum) });
    assert!(word != 0xd1c || context.groups.transfer.color[3].scale.to_bits() == value.to_bits());
    assert!(word != 0xd10 || context.groups.transfer.map_color == (value != 0.0));
}

/// 描く面と読む面は、形式の持つ面の語だけを受け付ける。
#[kani::proof]
#[kani::unwind(33)]
fn gl_command_sides() {
    let word: u32 = kani::any();
    for number in [SINGLE, DOUBLE] {
        let start = made(number);
        let two = start.format.buffers == Buffers::Double;
        assert!(two == (number == DOUBLE));
        let front = matches!(word, 0x400 | 0x404 | 0x406);
        let readable = front || two && matches!(word, 0x402 | 0x405);
        // GL_COLOR_ATTACHMENT0 は知っている面で、ウィンドウには無い。
        let known = 0x400 <= word && word <= 0x40c && word != 0x408 || word == 0x8ce0;
        let mut context = made(number);
        let allowed = readable || matches!(word, 0 | 0x408);
        assert!(context.apply(&mut Shared::default(), &Command::DrawBuffer(word)) == if allowed { Ok(()) } else if known { Err(GlError::InvalidOperation) } else { Err(GlError::InvalidEnum) });
        assert!(context.groups.color.draw.word() == if allowed { word } else { start.groups.color.draw.word() });
        assert!(context.apply(&mut Shared::default(), &Command::ReadBuffer(word)) == if readable { Ok(()) } else if known { Err(GlError::InvalidOperation) } else { Err(GlError::InvalidEnum) });
        assert!(context.groups.read.word() == if readable { word } else { start.groups.read.word() });
    }
}

/// 光と材質と霧と光の全体の、名前ごとの受け付け方。読む数の並び ([`Shape`]) は受け付ける名前だけが持つ。
#[kani::proof]
#[kani::unwind(33)]
fn gl_command_lighting() {
    let (which, name, value): (u32, u32, f32) = kani::any();
    let one = Given::One(value);
    let many = Given::Many([value, 1.0, 1.0, 1.0]);
    let known = |shape: Shape| shape != Shape::Unknown;
    let vector = |shape: Shape| matches!(shape, Shape::Three | Shape::Four | Shape::Color);

    // 一つの数で渡せば、並びの名前と知らない名前は同じ誤り。数を断るのは範囲の外だけ。
    let light = 0x4000 <= which && which <= 0x4007;
    let shape = Shape::of_light(name);
    assert!(known(shape) == (0x1200 <= name && name <= 0x1209));
    let (_, answer) = done(&Command::Light(which, name, one));
    let outside = value < 0.0 || name == 0x1205 && value > 128.0 || name == 0x1206 && value > 90.0 && value != 180.0;
    assert!(answer == if !light || shape != Shape::One { Err(GlError::InvalidEnum) } else if outside { Err(GlError::InvalidValue) } else { Ok(()) });

    let shape = Shape::of_scene(name);
    assert!(known(shape) == (0xb51 <= name && name <= 0xb53));
    let (context, answer) = done(&Command::LightModel(name, one));
    assert!(answer == if shape == Shape::One { Ok(()) } else { Err(GlError::InvalidEnum) });
    assert!(context.groups.lighting.local_viewer == (name == 0xb51 && value != 0.0) && context.groups.lighting.two_sided == (name == 0xb52 && value != 0.0));
    let (_, answer) = done(&Command::LightModel(name, many));
    assert!(answer.is_ok() == known(shape));

    let shape = Shape::of_material(name);
    let face = matches!(which, 0x404 | 0x405 | 0x408);
    let (context, answer) = done(&Command::Material(which, name, one));
    let sharp = (0.0..=128.0).contains(&value);
    assert!(answer == if shape == Shape::One && !sharp { Err(GlError::InvalidValue) } else if shape == Shape::One && face { Ok(()) } else { Err(GlError::InvalidEnum) });
    let [front, back] = context.groups.lighting.materials.map(|material| material.shininess.get());
    assert!(front == if answer.is_ok() && which != 0x405 { value } else { 0.0 } && back == if answer.is_ok() && which != 0x404 { value } else { 0.0 });

    let shape = Shape::of_fog(name);
    assert!(known(shape) == (0xb61 <= name && name <= 0xb66));
    let (context, answer) = done(&Command::Fog(name, one));
    let mode = [2048.0, 2049.0, 9729.0].contains(&value.trunc());
    assert!(answer == match name {
        0xb62 if value < 0.0 => Err(GlError::InvalidValue),
        0xb65 if !mode => Err(GlError::InvalidEnum),
        0xb61..=0xb65 => Ok(()),
        _ => Err(GlError::InvalidEnum),
    });
    assert!(name != 0xb63 || context.groups.fog.start.to_bits() == value.to_bits());
    let (context, answer) = done(&Command::Fog(0xb66, many));
    let [red, ..] = context.groups.fog.color;
    assert!(answer == Ok(()) && within(red, value, 0.0, 1.0));
    assert!(vector(Shape::of_fog(0xb66)));
}

/// 切り取る面は六つの語だけを受け付け、単位行列なら単精度にした式がそのまま残って、他の面は元のまま。
#[kani::proof]
#[kani::unwind(33)]
fn gl_command_planes() {
    let (word, other, equation): (u32, u32, [f32; 4]) = kani::any();
    kani::assume(equation.into_iter().all(f32::is_finite));
    let (context, answer) = done(&Command::ClipPlane(word, equation.map(f64::from)));
    let known = |word: u32| 0x3000 <= word && word <= 0x3005;
    assert!(answer == if known(word) { Ok(()) } else { Err(GlError::InvalidEnum) });
    let index = other.wrapping_sub(0x3000);
    if known(other) {
        let held = context.groups.planes[index as usize];
        assert!(other == word || held == [0.0; 4]);
        assert!(other != word || held == equation);
    }
}
