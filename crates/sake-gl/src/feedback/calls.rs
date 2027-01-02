//! ゲストの呼ぶ glFeedbackBuffer。

use sake_mem::guest::Va;
use sake_winapi::args::{GlEnum, GlInt};
use sake_winapi::step::{Answer, Halt};

use crate::select::Offered;
use crate::view::View;

/// `glFeedbackBuffer(size, type, buffer)`。
///
/// # 契約
/// - 後: [`crate::select::Selection::take_back`]。glBegin と glEnd の間は GL_INVALID_OPERATION @test(calls_keep_the_buffer) @test(sake::guests glfeedback::the_default_host_matches_windows)
pub fn feedback_buffer(mut state: View<'_>, (GlInt(size), GlEnum(kind), at): (GlInt, GlEnum, Va)) -> Result<Answer, Halt> {
    state.act(|context, _| context.selection.take_back(Offered { size, kind, at: at.get() }));
    Ok(Answer::new(0))
}

#[cfg(test)]
mod tests {
    use proptest::prelude::*;
    use sake_mem::guest::Va;
    use sake_winapi::args::{GlEnum, GlInt};

    use super::feedback_buffer;
    use crate::view::testing::Host;

    proptest! {
        /// 受け付けたバッファが残る。
        #[test]
        fn calls_keep_the_buffer(size in 0i32..32) {
            let mut host = Host::new();
            feedback_buffer(host.view(), (GlInt(size), GlEnum(0x600), Va::new(0x100))).unwrap();
            let kept = host.context.selection.returned().unwrap();
            prop_assert_eq!((kept.buffer.at, kept.buffer.size), (0x100, usize::try_from(size).unwrap()));
        }
    }
}
