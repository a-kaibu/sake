//! 文字列の関数の表。処理は [`sake_kernel32_core::strings`]。

use sake::win::api::{Api, Widths, api};
use sake_kernel32_core::strings::{lstrcat_a, lstrcat_w, lstrcpy_a, lstrcpy_w, lstrcpyn_a, lstrcpyn_w, lstrlen_a, lstrlen_w};

use crate::memory_of as memory;

/// 文字列の関数。32 ビットだけの行は、x64 のゲストで実機の記録を取っていない。
pub static APIS: [Api; 8] = [
    Api { widths: Widths::Narrow, ..api!(Kernel32, "lstrcpyA", pure(memory) lstrcpy_a) },
    api!(Kernel32, "lstrcpyW", pure(memory) lstrcpy_w),
    Api { widths: Widths::Narrow, ..api!(Kernel32, "lstrcatA", pure(memory) lstrcat_a) },
    api!(Kernel32, "lstrcatW", pure(memory) lstrcat_w),
    api!(Kernel32, "lstrcpynA", pure(memory) lstrcpyn_a),
    api!(Kernel32, "lstrcpynW", pure(memory) lstrcpyn_w),
    api!(Kernel32, "lstrlenA", pure(memory) lstrlen_a),
    api!(Kernel32, "lstrlenW", pure(memory) lstrlen_w),
];
