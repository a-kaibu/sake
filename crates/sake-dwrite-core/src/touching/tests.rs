//! 参照を頼む方法の試験の道具。

use sake_winapi::step::{Answer, Halt, Step};

use super::{Plan, Touch};

/// 頼みを全て受けて、頼んだ参照と答えを返す。
pub(crate) fn asked(mut step: Result<Step<Touch, Plan>, Halt>, mut resume: impl FnMut(Plan) -> Result<Step<Touch, Plan>, Halt>) -> (Vec<Touch>, Result<Answer, Halt>) {
    let mut touches = Vec::new();
    loop {
        match step {
            Ok(Step::Ask(touch, plan)) => {
                touches.push(touch);
                step = resume(plan);
            }
            Ok(Step::Done(answer)) => return (touches, Ok(answer)),
            Err(halt) => return (touches, Err(halt)),
        }
    }
}
