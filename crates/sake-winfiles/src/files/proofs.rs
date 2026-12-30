//! 開けない訳の最後のエラーの性質。

use super::{Obstacle, obstacle_error};
use sake_winapi::error::WinError;

/// 開けない訳の最後のエラー。
#[kani::proof]
#[kani::unwind(1)]
fn create_file_obstacles() {
    assert!(obstacle_error(Obstacle::Sharing) == WinError::SHARING_VIOLATION);
    assert!(obstacle_error(Obstacle::Vanishing) == WinError::ACCESS_DENIED);
}
