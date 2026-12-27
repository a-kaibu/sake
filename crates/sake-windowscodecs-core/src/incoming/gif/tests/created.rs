//! 作成をたどって、最初の絵を見つけるまで進める。

use super::super::super::fake::Fake;
use super::super::{Found, Step, Walk};

/// 流れを `fake` に読ませて、作成の呼び順をたどる。
pub(in crate::incoming::gif) fn created(fake: &mut Fake<'_>) -> Found {
    let (mut walk, mut ask) = Walk::new();
    loop {
        let answer = fake.answer(&ask);
        match walk.step(&answer) {
            Step::Ask(next) => ask = next,
            Step::Found(found) => return found,
            end @ (Step::Loaded(_) | Step::Failed(_) | Step::Ended | Step::Cut | Step::Unmeasured) => panic!("{end:?}"),
        }
    }
}
