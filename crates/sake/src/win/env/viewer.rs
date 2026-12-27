//! 描いた面を見せる先の借り方。

use super::Env;
use crate::host::screen::Viewer;

impl Env<'_> {
    /// 描いた面を見せる先。
    pub const fn viewer(&mut self) -> Viewer<'_> {
        Viewer { now: self.kernel.now(), outputs: self.outputs }
    }
}
