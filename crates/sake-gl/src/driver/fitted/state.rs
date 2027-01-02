//! glGetBooleanv・glGetIntegerv・glGetFloatv・glGetDoublev。ラスタの位置と色のビット数は、描く先の今の面で決まる
//! (guest/glshare.golden)。

use core::fmt::Debug;
use core::marker::PhantomData;

use sake_mem::guest::Va;
use sake_winapi::args::GlEnum;
use sake_winapi::step::{Answer, Halt};

use super::OnSurface;
use crate::buffer;
use crate::driver::Stage;
use crate::driver::calls::Wgl;
use crate::error::GlError;
use crate::framebuffer::{self, Way};
use crate::query::calls::Written;
use crate::value::Value;
use crate::view::View;

/// glGet の一つ。`T` は読む側の型。
#[derive(Debug)]
pub struct GetState<T>(PhantomData<T>);

impl<T: Written + Debug + 'static> OnSurface for GetState<T> {
    type Args = (GlEnum, Va);
    type Kept = (u32, Va);

    fn keep((GlEnum(name), at): (GlEnum, Va)) -> (u32, Va) {
        (name, at)
    }

    fn run(state: &mut Wgl<'_>, (name, at): (u32, Va)) -> Result<Answer, Halt> {
        let Some(Stage { context, shared, frame }) = state.driver.stage(state.thread) else { return Ok(Answer::new(0)) };
        // GL_NAME_STACK_DEPTH
        if name == 0xd70 && context.selection.depth().is_none() {
            return Err(Halt::Refused(crate::cases::GlCase::LostNameDepth.into()));
        }
        context.restore_color();
        let look = match framebuffer::blank(context, shared) {
            Some(offscreen) => offscreen.look(),
            None => frame.look(),
        };
        let bits = context.framebuffers.current(Way::Draw).and_then(|held| held.bits(shared, name));
        // 2.x で足された値の名前は、GDI Generic には無い。
        let hidden = !state.exact && buffer::is_modern_name(name);
        let read = if hidden {
            Err(GlError::InvalidEnum)
        } else {
            match bits {
                Some(bits) => context.outside().map(|()| vec![Value::Int(bits.cast_signed())]),
                None => context.get(name, look),
            }
        };
        let values: Option<Vec<Value>> = match read {
            Ok(values) => Some(values),
            Err(error) => {
                context.record(error);
                None
            }
        };
        View { current: Some((context, shared)), guest: state.guest.reborrow() }.store::<T>(at, values)
    }
}
