//! パイプの関数の最後のエラー。

use crate::error::WinError;

/// ERROR_BROKEN_PIPE: 相手の端が閉じて、読むものが無い。
pub const BROKEN_PIPE: WinError = WinError::code::<109>();
/// ERROR_BAD_PIPE: 頼みに合わない段階か読み方。
pub const BAD_PIPE: WinError = WinError::code::<230>();
/// ERROR_PIPE_BUSY: 空いているパイプが無いか、読んでいないものがある。
pub const PIPE_BUSY: WinError = WinError::code::<231>();
/// ERROR_NO_DATA: 相手の端が閉じた書き込みと、待たない端の空の読み出し。
pub const NO_DATA: WinError = WinError::code::<232>();
/// ERROR_PIPE_NOT_CONNECTED: サーバーが切った。
pub const PIPE_NOT_CONNECTED: WinError = WinError::code::<233>();
/// ERROR_PIPE_CONNECTED: もうつながっている。
pub const PIPE_CONNECTED: WinError = WinError::code::<535>();
/// ERROR_PIPE_LISTENING: 相手を待っている。
pub const PIPE_LISTENING: WinError = WinError::code::<536>();
