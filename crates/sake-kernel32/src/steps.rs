//! 本体が渡す、待ちか読み書きか手続きが終わった後の続き。続きの中身は、待ちを始めた関数のモジュールにある。

use sake::win::leaf::{Hooks, Kernel32Steps};

/// kernel32 が受ける本体の出来事。
pub(crate) const HOOKS: Hooks = Hooks {
    kernel32: Some(Kernel32Steps {
        waited: crate::wait::resumed,
        overlapped: sake::win::kernel32::overlapped::settled,
        delivered: crate::apc::returned,
        copied: crate::copyex::returned,
    }),
    ..Hooks::NONE
};
