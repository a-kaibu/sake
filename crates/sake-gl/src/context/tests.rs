//! 決まった入力と性質で確かめる。

use sake_geom::Size;
use super::{ATTRIB_DEPTH, Context};
use crate::enable::Cap;
use crate::enable::Mask;
use crate::error::GlError;
use crate::format::Number;
use crate::matrix::Matrix;
use crate::shared::Shared;
use crate::names::{MatrixMode, Primitive};

pub(crate) fn context() -> Context {
    Context::new(Number::new(1).unwrap().format(), Size { width: 16, height: 16 })
}

#[test]
fn units_keep_their_own_state() {
    let mut context = Context::new(Number::new(1).unwrap().format(), Size { width: 8, height: 8 });
    context.groups.enables.switch(Cap::Texture2d, true);
    context.matrices.texture.load(Matrix::IDENTITY.scaled(2.0, 1.0, 1.0));
    context.activate(1);
    assert_eq!((context.groups.enables.has(Cap::Texture2d), context.matrices.texture.top()), (false, Matrix::IDENTITY));
    context.activate(1);
    context.activate(0);
    assert_eq!((context.groups.enables.has(Cap::Texture2d), context.matrices.texture.top()), (true, Matrix::IDENTITY.scaled(2.0, 1.0, 1.0)));
}

#[test]
fn only_the_first_error_is_kept() {
    let mut context = context();
    assert_eq!(context.ask_error(), None);
    context.record(GlError::InvalidEnum);
    context.record(GlError::InvalidValue);
    assert_eq!((context.ask_error(), context.ask_error()), (Some(GlError::InvalidEnum), None));
    // glBegin と glEnd の間の glGetError は、覚えていた誤りを GL_INVALID_OPERATION に替える。
    context.record(GlError::InvalidEnum);
    assert_eq!(context.outside(), Ok(()));
    context.drawing = Some(Primitive::Points);
    assert_eq!(context.outside(), Err(GlError::InvalidOperation));
    assert_eq!(context.ask_error(), Some(GlError::InvalidOperation));
    context.drawing = None;
    assert_eq!((context.ask_error(), context.ask_error()), (Some(GlError::InvalidOperation), None));
}

#[test]
fn a_driver_context_keeps_the_error_from_before_begin() {
    let mut context = context();
    context.groups.exact = true;
    context.record(GlError::InvalidEnum);
    context.drawing = Some(Primitive::Points);
    assert_eq!(context.ask_error(), None);
    context.drawing = None;
    assert_eq!((context.ask_error(), context.ask_error()), (Some(GlError::InvalidEnum), None));
    context.drawing = Some(Primitive::Points);
    assert_eq!(context.ask_error(), None);
    context.drawing = None;
    assert_eq!(context.ask_error(), Some(GlError::InvalidOperation));
}

#[test]
fn steps_change_the_selected_matrix() {
    let moved = Matrix::translation(1.0, 2.0, 3.0);
    for (mode, limit) in [(MatrixMode::Modelview, 32), (MatrixMode::Projection, 10), (MatrixMode::Texture, 10)] {
        let mut context = context();
        context.groups.matrix = mode;
        assert_eq!(context.pop_matrix(), Err(GlError::StackUnderflow));
        for _ in 1..limit {
            context.push_matrix().unwrap();
        }
        assert_eq!(context.push_matrix(), Err(GlError::StackOverflow));
        context.step(|_| moved);
        let tops = [context.matrices.modelview.top(), context.matrices.projection.top(), context.matrices.texture.top()];
        assert_eq!(tops.iter().filter(|top| **top == moved).count(), 1);
        let depths = [context.matrices.modelview.depth(), context.matrices.projection.depth(), context.matrices.texture.depth()];
        assert_eq!(depths.iter().filter(|depth| **depth == limit).count(), 1);
        context.reset_matrix();
        assert_eq!([context.matrices.modelview.top(), context.matrices.projection.top(), context.matrices.texture.top()], [Matrix::IDENTITY; 3]);
        context.pop_matrix().unwrap();
    }
}

#[test]
fn attributes_come_back_in_order() {
    let mut context = context();
    assert_eq!(context.pop_attributes(&mut Shared::default()), Err(GlError::StackUnderflow));
    for size in 0..ATTRIB_DEPTH {
        context.groups.point_size = f32::from(u8::try_from(size).unwrap());
        context.push_attributes(Mask(0x2)).unwrap();
    }
    assert_eq!(context.push_attributes(Mask(0x2)), Err(GlError::StackOverflow));
    context.groups.line.width = 9.0;
    context.pop_attributes(&mut Shared::default()).unwrap();
    assert_eq!((context.attribute_depth(), context.groups.point_size, context.groups.line.width), (15, 15.0, 9.0));
    context.pop_attributes(&mut Shared::default()).unwrap();
    assert_eq!(context.groups.point_size, 14.0);
}
