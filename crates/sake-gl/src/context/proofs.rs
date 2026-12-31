//! 文脈の積み場と誤りの Kani の証明。

use sake_geom::Size;
use crate::shared::Shared;
use crate::texture::{Held, Pair, Textures};
use super::Context;
use crate::command::Command;
use crate::enable::{Cap, Group, Mask};
use crate::error::GlError;
use crate::format::Number;
use crate::matrix::{Matrix, Planes};
use crate::names::{MatrixMode, Primitive};

/// 作ったばかりの文脈。
pub(crate) fn fresh() -> Context {
    let Some(number) = Number::new(1) else { unreachable!() };
    Context::new(number.format(), Size { width: 16, height: 16 })
}

/// 覚えるのは最初の誤りだけ。glGetError は読んで消し、glBegin と glEnd の間なら GL_INVALID_OPERATION に替える。
#[kani::proof]
#[kani::unwind(33)]
fn gl_first_error() {
    let any = || match kani::any::<u8>() % 6 {
        0 => GlError::InvalidEnum,
        1 => GlError::InvalidValue,
        2 => GlError::InvalidOperation,
        3 => GlError::StackOverflow,
        4 => GlError::StackUnderflow,
        _ => GlError::OutOfMemory,
    };
    let (first, second) = (any(), any());
    let mut context = fresh();
    assert!(context.ask_error().is_none());
    context.record(first);
    context.record(second);
    if kani::any() {
        context.drawing = Some(Primitive::Points);
        assert!(context.ask_error() == Some(GlError::InvalidOperation));
        context.drawing = None;
        assert!(context.ask_error() == Some(GlError::InvalidOperation));
    } else {
        assert!(context.ask_error() == Some(first));
    }
    assert!(context.ask_error().is_none());
    assert!(0x500 <= first.code() && first.code() <= 0x505 && (first.code() == second.code()) == (first == second));
}

/// 行列の呼び出しは選んだ積み場の一番上だけを変え、積んだ行列は下ろすと同じビットで戻る。
#[kani::proof]
#[kani::unwind(33)]
fn gl_matrix_stacks() {
    let (parts, column, row): ([[f32; 4]; 4], usize, usize) = kani::any();
    kani::assume(column < 4 && row < 4);
    let given = Matrix(parts);
    // どの数でも成り立つので、一つを選んで比べる。
    let part = |matrix: Matrix| matrix.0[column][row].to_bits();
    const MODES: [MatrixMode; 3] = [MatrixMode::Modelview, MatrixMode::Projection, MatrixMode::Texture];
    for mode in MODES {
        let mut context = fresh();
        context.groups.matrix = mode;
        let holds = |context: &Context, expected: Matrix| {
            let tops = [context.matrices.modelview.top(), context.matrices.projection.top(), context.matrices.texture.top()];
            MODES.into_iter().zip(tops).all(|(other, top)| part(top) == part(if other == mode { expected } else { Matrix::IDENTITY }))
        };
        assert!(context.apply(&mut Shared::default(), &Command::PopMatrix) == Err(GlError::StackUnderflow));
        assert!(context.apply(&mut Shared::default(), &Command::LoadMatrix(given)) == Ok(()));
        assert!(holds(&context, given));
        assert!(context.apply(&mut Shared::default(), &Command::PushMatrix) == Ok(()));
        assert!(holds(&context, given));
        assert!(context.apply(&mut Shared::default(), &Command::LoadIdentity) == Ok(()));
        assert!(holds(&context, Matrix::IDENTITY));
        assert!(context.apply(&mut Shared::default(), &Command::PopMatrix) == Ok(()));
        assert!(holds(&context, given));
    }
}

/// 掛ける呼び出しは単位行列に掛けて渡した数を残し、投影は平らな箱と 0 以下の距離だけを断る。
#[kani::proof]
#[kani::unwind(33)]
fn gl_matrix_products() {
    let (x, y, z): (f32, f32, f32) = kani::any();
    kani::assume(x.is_finite() && y.is_finite() && z.is_finite());
    let top = |command: &Command| {
        let mut context = fresh();
        (context.apply(&mut Shared::default(), command), context.matrices.modelview.top())
    };
    let Matrix([a, b, c, d]) = Matrix::IDENTITY;
    assert!(top(&Command::MultMatrix(Matrix::translation(x, y, z))) == (Ok(()), Matrix([a, b, c, [x, y, z, 1.0]])));
    assert!(top(&Command::Scale([x, y, z])) == (Ok(()), Matrix([[x, 0.0, 0.0, 0.0], [0.0, y, 0.0, 0.0], [0.0, 0.0, z, 0.0], d])));
}

/// 投影の行列は、平らな箱と、frustum なら 0 以下の距離だけを断る。
#[kani::proof]
#[kani::unwind(33)]
fn gl_matrix_projections() {
    let (left, right, bottom, top, near, far) = kani::any();
    let flat = left == right || bottom == top || near == far;
    let planes = Planes { left, right, bottom, top, near, far };
    assert!(planes.parallel() == if flat { Err(GlError::InvalidValue) } else { Ok(()) });
    assert!(planes.perspective() == if flat || near <= 0.0 || far <= 0.0 { Err(GlError::InvalidValue) } else { Ok(()) });
}

/// テクスチャの名前を戻すのを何もしないものにする (名前の表は、状態の組の戻し方の証明に要らず、解けなくなる)。
fn keep_names(_: &mut Textures, _: &mut Shared, _: &[Pair<Held>]) -> Result<(), GlError> {
    Ok(())
}

/// 状態を積んで変えて下ろすと、マスクの組だけが戻る。テクスチャの名前の戻し方は sake-gl の texture の試験が見る。
#[kani::proof]
#[kani::stub(Textures::give_back_all, keep_names)]
#[kani::unwind(66)]
fn gl_attributes() {
    let (mask, width, size): (u32, f32, f32) = kani::any();
    kani::assume(width > 0.0 && size > 0.0);
    let mut context = fresh();
    assert!(context.apply(&mut Shared::default(), &Command::PopAttrib) == Err(GlError::StackUnderflow));
    assert!(context.apply(&mut Shared::default(), &Command::PushAttrib(mask)) == Ok(()));
    for command in [Command::LineWidth(width), Command::PointSize(size), Command::MatrixMode(0x1701), Command::DepthMask(7), Command::ClearStencil(9), Command::Enable(0xb71, true)] {
        assert!(context.apply(&mut Shared::default(), &command) == Ok(()));
    }
    assert!(context.attribute_depth() == 1 && context.apply(&mut Shared::default(), &Command::PopAttrib) == Ok(()) && context.attribute_depth() == 0);
    let has = |group| Mask(mask).has(group);
    let groups = &context.groups;
    assert!(groups.line.width == if has(Group::Line) { 1.0 } else { width });
    assert!(groups.point_size == if has(Group::Point) { 1.0 } else { size });
    assert!((groups.matrix == MatrixMode::Modelview) == has(Group::Transform));
    assert!(groups.depth.write == if has(Group::DepthBuffer) { 1 } else { 7 });
    assert!(groups.stencil.clear == if has(Group::StencilBuffer) { 0 } else { 9 });
    assert!(groups.enables.has(Cap::DepthTest) != (has(Group::Enable) || has(Group::DepthBuffer)));
}
