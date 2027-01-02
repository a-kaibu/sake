//! ファイバーごとの記憶域 (kernel32 の `FlsAlloc`・`FlsGetValue`・`FlsSetValue`・`FlsFree`)。Visual C++ 2005
//! 以降の C の実行時は起動で後始末の関数つきの番号を取り、スレッドごとの欄を置く。
//!
//! Windows 実機で測った決まり (guest/fls.golden・guest/flsorder.golden):
//! - 番号は 1 から 4079 まで (4079 個)。新しい番号は、使っている番号の最も大きいものの次 (使っていなければ 1)。
//!   放した小さい番号は、それより大きい番号を使っている間は渡さない。尽きれば FLS_OUT_OF_INDEXES と
//!   ERROR_NOT_ENOUGH_MEMORY。番号を取っても、スレッドに残った前の値は消さない。
//! - スレッドの欄は、そのスレッドが初めて `FlsSetValue` したときに作る。欄の無いスレッドの `FlsGetValue` は
//!   0 と ERROR_INVALID_PARAMETER。欄があれば、番号を使っているかに関わらず値を返して最後のエラーを 0 にする。
//! - `FlsSetValue` は番号を使っているかを確かめずに置く。範囲の外は ERROR_INVALID_PARAMETER。
//! - `FlsFree` は使っていない番号なら ERROR_INVALID_PARAMETER で FALSE。使っていれば全てのスレッドのその番号の
//!   値を消し、後始末の関数があれば 0 でない値ごとに呼んだスレッドの上で呼んでから TRUE。
//!
//! 値は番地の幅で持つ: x64 の C の実行時は、作りかけの印に幅いっぱいの -1 を置く (guest/x64fls.golden)。

use sake::win::api::{Api, api};
use sake::win::kernel32::fiber_slots::fiber_slots;
use sake_kernel32_core::thread::fls::calls::{fls_alloc, fls_get_value, fls_get_value2, fls_set_value};
use sake_kernel32_core::thread::fls::freeing::FlsFree;

use crate::leaving::Leavings;

/// FlsAlloc ほか、ファイバーの記憶域の関数。
pub static APIS: [Api; 5] = [
    api!(Kernel32, "FlsAlloc", pure(fiber_slots) fls_alloc),
    api!(Kernel32, "FlsGetValue", address_answer pure(fiber_slots) fls_get_value),
    api!(Kernel32, "FlsGetValue2", address_answer pure(fiber_slots) fls_get_value2),
    api!(Kernel32, "FlsSetValue", pure(fiber_slots) fls_set_value),
    api!(Kernel32, "FlsFree", step(fiber_slots, via Leavings) FlsFree),
];
