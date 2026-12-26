//! 呼び出し ([`Context::apply`]) の Kani の証明: ゲストの渡すどの語と数でも、受け付ける範囲と残る値が決めた通りで、誤りなら状態が変わらない。

use crate::frame::Dims;
use crate::query::Ask;
use crate::shared::Shared;
use super::layout::Shape;
use super::{Command, Given};
use crate::array::Array;
use crate::context::Context;
use crate::enable::Cap;
use crate::error::GlError;
use crate::format::{Buffers, Number};
use crate::matrix::Matrix;
use crate::names::{HintTarget, Primitive};
use crate::pixel::{Amount, Store};
use crate::query::Look;

/// 一枚の面だけの形式。
const SINGLE: u32 = 1;
/// 二枚の面の形式。
const DOUBLE: u32 = 3;

/// 形式 `number` で作ったばかりの文脈。
fn made(number: u32) -> Context {
    let Some(number) = Number::new(number) else { unreachable!() };
    Context::new(number.format(), Dims { width: 16, height: 16 })
}

/// 作ったばかりの文脈。
fn fresh() -> Context {
    made(SINGLE)
}

/// `command` を行った答え。
fn done(command: &Command) -> (Context, Result<(), GlError>) {
    let mut context = fresh();
    let answer = context.apply(&mut Shared::default(), command);
    (context, answer)
}

/// 語 `word` を状態の `held` に置く `command` は、`known` の語だけを受け付けてその語を残し、他は GL_INVALID_ENUM で前の語のまま。
fn sets(command: &Command, word: u32, known: bool, held: impl Fn(&Context) -> u32) {
    let before = held(&fresh());
    let (context, answer) = done(command);
    assert!(answer == if known { Ok(()) } else { Err(GlError::InvalidEnum) });
    assert!(held(&context) == if known { word } else { before });
}

/// 範囲: 全ての 32 ビットの語。語を一つ受け取る七つの呼び出しの受け付け方と残る語。
#[kani::proof]
#[kani::unwind(33)]
fn gl_command_words() {
    let word: u32 = kani::any();
    sets(&Command::Begin(word), word, word <= 9, |context| context.drawing.map_or(u32::MAX, |primitive| primitive.word()));
    sets(&Command::MatrixMode(word), word, 0x1700 <= word && word <= 0x1702, |context| context.groups.matrix.word());
    sets(&Command::CullFace(word), word, matches!(word, 0x404 | 0x405 | 0x408), |context| context.groups.polygon.cull.word());
    sets(&Command::FrontFace(word), word, matches!(word, 0x900 | 0x901), |context| context.groups.polygon.front.word());
    sets(&Command::ShadeModel(word), word, matches!(word, 0x1d00 | 0x1d01), |context| context.groups.shade.word());
    sets(&Command::LogicOp(word), word, 0x1500 <= word && word <= 0x150f, |context| context.groups.color.logic.word());
    sets(&Command::DepthFunc(word), word, 0x200 <= word && word <= 0x207, |context| context.groups.depth.compare.word());
}

/// 二つ以上の語の呼び出しは、全ての語を知っているときだけ受け付け、断れば前の値のまま。
#[kani::proof]
#[kani::unwind(33)]
fn gl_command_pairs() {
    let (first, second): (u32, u32) = kani::any();
    let face = |word: u32| matches!(word, 0x404 | 0x405 | 0x408);
    let known = |known: bool| if known { Ok(()) } else { Err(GlError::InvalidEnum) };

    let (context, answer) = done(&Command::BlendFunc(first, second));
    let shared = |word: u32| word <= 1 || 0x302 <= word && word <= 0x305;
    let allowed = (shared(first) || 0x306 <= first && first <= 0x308) && (shared(second) || 0x300 <= second && second <= 0x301);
    let (source, dest) = context.groups.color.blend;
    assert!(answer == known(allowed));
    assert!([source.word(), dest.word()] == if allowed { [first, second] } else { [1, 0] });

    let (context, answer) = done(&Command::PolygonMode(first, second));
    let allowed = face(first) && 0x1b00 <= second && second <= 0x1b02;
    let kept = |side: u32| if allowed && (first == side || first == 0x408) { second } else { 0x1b02 };
    assert!(answer == known(allowed));
    assert!(context.groups.polygon.modes.map(|mode| mode.word()) == [kept(0x404), kept(0x405)]);

}

/// ステンシルと材質の色の呼び出しも、全ての語を知っているときだけ受け付ける。
#[kani::proof]
#[kani::unwind(33)]
fn gl_command_triples() {
    let (first, second, third): (u32, u32, u32) = kani::any();
    let compares = |word: u32| 0x200 <= word && word <= 0x207;
    let face = |word: u32| matches!(word, 0x404 | 0x405 | 0x408);
    let known = |known: bool| if known { Ok(()) } else { Err(GlError::InvalidEnum) };

    let (context, answer) = done(&Command::StencilOp([first, second, third]));
    let operation = |word: u32| matches!(word, 0 | 0x150a | 0x1e00..=0x1e03);
    let allowed = operation(first) && operation(second) && operation(third);
    assert!(answer == known(allowed));
    assert!(context.groups.stencil.operations.map(|held| held.word()) == if allowed { [first, second, third] } else { [0x1e00; 3] });

    let (context, answer) = done(&Command::StencilFunc(first, second.cast_signed(), third));
    let stencil = context.groups.stencil;
    assert!(answer == known(compares(first)));
    assert!(!compares(first) || (stencil.compare.word() == first && i32::from(stencil.reference) == second.cast_signed().clamp(0, 255) && u32::from(stencil.mask) == third & 0xff));
    assert!(compares(first) || (stencil.compare.word() == 0x207 && stencil.reference == 0 && stencil.mask == 0xff));

    let (context, answer) = done(&Command::ColorMaterial(first, second));
    let (side, color) = context.groups.lighting.tracking;
    let allowed = face(first) && matches!(second, 0x1200..=0x1202 | 0x1600 | 0x1602);
    assert!(answer == known(allowed));
    assert!([side.word(), color.word()] == if allowed { [first, second] } else { [0x408, 0x1602] });
}

/// 品質の望みは、五つの対象の一つだけを変える。
#[kani::proof]
#[kani::unwind(33)]
fn gl_command_hint() {
    let (first, second): (u32, u32) = kani::any();
    let (context, answer) = done(&Command::Hint(first, second));
    let allowed = 0xc50 <= first && first <= 0xc54 && 0x1100 <= second && second <= 0x1102;
    assert!(answer == if allowed { Ok(()) } else { Err(GlError::InvalidEnum) });
    if let Some(target) = HintTarget::new(kani::any()) {
        assert!(context.groups.hints.get(target).word() == if allowed && target.word() == first { second } else { 0x1100 });
    }
}

/// 機能の入り切りは、知っている語だけを受け付け、その機能だけを変える (評価器の最後の一つだけは切れない)。
#[kani::proof]
#[kani::unwind(33)]
fn gl_command_enable() {
    let (word, other, on): (u32, u32, bool) = kani::any();
    let (context, answer) = done(&Command::Enable(word, on));
    let (held, before) = (Cap::new(word), fresh().groups.enables);
    assert!(answer == held.map(|_| ()).ok_or(GlError::InvalidEnum));
    assert!(held.is_none_or(|cap| cap.word() == word && context.groups.enables.has(cap) == on));
    if let Some(other) = Cap::new(other) && held != Some(other) {
        assert!(context.groups.enables.has(other) == before.has(other));
    }
    assert!(context.enabled(word) == if Array::new(word).is_some() { Ok(false) } else { held.map(|_| on).ok_or(GlError::InvalidEnum) });
}

/// 一つか二つの成分の `value` を `low` から `high` にした値 (NaN は NaN のまま)。
fn within(held: f32, value: f32, low: f32, high: f32) -> bool {
    low <= held && held <= high && (held == value || value < low && held == low || value > high && held == high) || value.is_nan() && held.is_nan()
}

/// 数の呼び出しは、決めた範囲の値を残し、負の大きさと 0 以下の太さを GL_INVALID_VALUE で断る。
#[kani::proof]
#[kani::unwind(33)]
fn gl_command_ranges() {
    let (x, y, width, height): (i32, i32, i32, i32) = kani::any();
    let sized = if width < 0 || height < 0 { Err(GlError::InvalidValue) } else { Ok(()) };
    let (context, answer) = done(&Command::Viewport([x, y, width, height]));
    let area = context.groups.viewport.area;
    assert!(answer == sized);
    assert!([i64::from(area.x), i64::from(area.y), i64::from(area.width), i64::from(area.height)] == if sized.is_ok() { [i64::from(x), i64::from(y), i64::from(width.min(16384)), i64::from(height.min(16384))] } else { [0, 0, 16, 16] });
    let (context, answer) = done(&Command::Scissor([x, y, width, height]));
    let area = context.groups.scissor;
    assert!(answer == sized);
    assert!([i64::from(area.x), i64::from(area.y), i64::from(area.width), i64::from(area.height)] == if sized.is_ok() { [i64::from(x), i64::from(y), i64::from(width), i64::from(height)] } else { [0, 0, 16, 16] });

    let size: f32 = kani::any();
    let thick = if size <= 0.0 { Err(GlError::InvalidValue) } else { Ok(()) };
    let kept = if thick.is_ok() { size } else { 1.0 }.to_bits();
    let (context, answer) = done(&Command::LineWidth(size));
    assert!(answer == thick && context.groups.line.width.to_bits() == kept);
    let (context, answer) = done(&Command::PointSize(size));
    assert!(answer == thick && context.groups.point_size.to_bits() == kept);

    let pattern: u16 = kani::any();
    let (context, answer) = done(&Command::LineStipple(x, pattern));
    assert!(answer == Ok(()) && i32::from(context.groups.line.factor) == x.clamp(1, 255) && context.groups.line.pattern == pattern);

    let word: u32 = kani::any();
    let (context, answer) = done(&Command::AlphaFunc(word, size));
    let (compare, reference) = context.groups.color.alpha;
    let known = 0x200 <= word && word <= 0x207;
    assert!(answer == if known { Ok(()) } else { Err(GlError::InvalidEnum) });
    assert!(if known { compare.word() == word && within(reference, size, 0.0, 1.0) } else { compare.word() == 0x207 && reference == 0.0 });
}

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
    assert!(current.coords.map(f32::to_bits) == color.map(f32::to_bits));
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
        let known = 0x400 <= word && word <= 0x40c && word != 0x408;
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
