//! 呼び出し ([`Context::apply`]) の Kani の証明: ゲストの渡すどの語と数でも、受け付ける範囲と残る値が決めた通りで、誤りなら状態が変わらない。

use sake_geom::Size;
use crate::shared::Shared;
use super::Command;
use crate::array::Array;
use crate::context::Context;
use crate::enable::Cap;
use crate::error::GlError;
use crate::format::Number;
use crate::names::HintTarget;

/// 一枚の面だけの形式。
pub(super) const SINGLE: u32 = 1;
/// 二枚の面の形式。
pub(super) const DOUBLE: u32 = 3;

/// 形式 `number` で作ったばかりの文脈。
pub(super) fn made(number: u32) -> Context {
    let Some(number) = Number::new(number) else { unreachable!() };
    Context::new(number.format(), Size { width: 16, height: 16 })
}

/// 作ったばかりの文脈。
pub(super) fn fresh() -> Context {
    made(SINGLE)
}

/// `command` を行った答え。
pub(super) fn done(command: &Command) -> (Context, Result<(), GlError>) {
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

/// 範囲: 全ての 32 ビットの語。図形と面の向きの語を一つ受け取る四つの呼び出しの受け付け方と残る語。
#[kani::proof]
#[kani::unwind(33)]
fn gl_command_words() {
    let word: u32 = kani::any();
    sets(&Command::Begin(word), word, word <= 9, |context| context.drawing.map_or(u32::MAX, |primitive| primitive.word()));
    sets(&Command::MatrixMode(word), word, 0x1700 <= word && word <= 0x1702, |context| context.groups.matrix.word());
    sets(&Command::CullFace(word), word, matches!(word, 0x404 | 0x405 | 0x408), |context| context.groups.polygon.cull.word());
    sets(&Command::FrontFace(word), word, matches!(word, 0x900 | 0x901), |context| context.groups.polygon.front.word());
}

/// 範囲: 全ての 32 ビットの語。塗り方と画素の比べ方の語を一つ受け取る三つの呼び出しの受け付け方と残る語。
#[kani::proof]
#[kani::unwind(33)]
fn gl_command_modes() {
    let word: u32 = kani::any();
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
    let (held, before) = (Cap::offered(word, false), fresh().groups.enables);
    assert!(answer == held.map(|_| ()).ok_or(GlError::InvalidEnum));
    assert!(held.is_none_or(|cap| cap.word() == word && context.groups.enables.has(cap) == on));
    if let Some(other) = Cap::new(other) && held != Some(other) {
        assert!(context.groups.enables.has(other) == before.has(other));
    }
    assert!(context.enabled(word) == if Array::new(word).is_some() { Ok(false) } else { held.map(|_| on).ok_or(GlError::InvalidEnum) });
}

/// 一つか二つの成分の `value` を `low` から `high` にした値 (NaN は NaN のまま)。
pub(super) fn within(held: f32, value: f32, low: f32, high: f32) -> bool {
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
