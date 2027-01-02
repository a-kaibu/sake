//! 利用者とグループの番号と、権限の呼び出し。

use sake_linux_core::capability::Access;
use sake_linux_core::userns::table::Side;

use crate::thread::IdWidth;

/// 識別を替える呼び出し。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum IdentityCall {
    /// setuid・setgid。
    SetId(Side, IdWidth),
    /// setfsuid・setfsgid。
    FileOwner(Side, IdWidth),
    /// capget・capset。
    Capabilities(Access),
}
