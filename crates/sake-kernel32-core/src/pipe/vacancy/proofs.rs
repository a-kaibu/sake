//! 名前の空きの決め方の性質。

use super::{Vacancy, judged};
use crate::pipe::link::Stage;

/// 他の名前のパイプか、名前のパイプの段階のどれか。
fn any_stage() -> Option<Stage> {
    match kani::any::<u8>() {
        0 => Some(Stage::Listening),
        1 => Some(Stage::Connected),
        2 => Some(Stage::Closing),
        3 => Some(Stage::Disconnected),
        _ => None,
    }
}

/// 空くのは相手を待つパイプのあるときだけ、名前が無いのはその名前のパイプが一つも無いときだけ。
#[kani::proof]
#[kani::unwind(5)]
fn pipe_vacancy() {
    let stages = [any_stage(), any_stage(), any_stage()];
    let [one, two, three] = stages;
    let listening = one == Some(Stage::Listening) || two == Some(Stage::Listening) || three == Some(Stage::Listening);
    let nothing = one.is_none() && two.is_none() && three.is_none();
    match judged(stages.into_iter()) {
        Some(Vacancy::Free) => assert!(listening),
        Some(Vacancy::Missing) => assert!(nothing),
        None => assert!(!listening && !nothing),
    }
}
