//! 名前の空きの決め方 ([`judged`]) の性質。Windows 実機との照合は guest/npopen.c の縦断試験。

use super::judged;
use crate::win::error::WinError;
use crate::win::kernel32::pipe::link::Stage;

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
        Some(Ok(())) => assert!(listening),
        Some(Err(error)) => assert!(nothing && error == WinError::FILE_NOT_FOUND),
        None => assert!(!listening && !nothing),
    }
}
