//! kernel32 の GlobalMemoryStatus と GlobalMemoryStatusEx。
//!
//! Windows 実機 (guest/krkrboot.golden、CI の windows-2025 の 32 ビットのプロセス) で測った値: 長さは渡した dwLength に
//! 関わらず 32 を書く。物理のメモリの全体は 2 GB を超えるので 0x7FFFFFFF に、頁ファイルの全体は 4 GB を超えるので
//! 0xFFFFFFFF に切り詰めて見せる。仮想の空間は 0x7FFE0000 (0x10000 から 0x7FFEFFFF)。空きは全体を超えず、0 でない。
//! sake の空きの物理と頁ファイルは、切り詰めた全体と同じ (切り詰めの上限より多く空いている機械として見せる)。
//! 使用率はその二つから求めた 0。仮想の空きは、全体から利用者の範囲の確保 (VirtualAlloc・イメージ・スタック・ヒープ)
//! の長さを引いたもの。最後のエラーは変えない。
//!
//! GlobalMemoryStatusEx は切り詰めない 64 ビットの量を書く (guest/machinfo.golden)。長さの欄が 64 でなければ何も書かずに
//! ERROR_INVALID_PARAMETER で FALSE。物理と頁ファイルの量はページの倍数で、頁ファイルの全体は物理の全体以上、仮想の
//! 全体と空きは GlobalMemoryStatus と同じ値、拡張の空きは 0。
//!
//! 処理は [`sake_kernel32_core::memory::status`] にある。

use sake::win::api::{Api, api};
pub use sake::win::kernel32::memory_status::PHYSICAL_LIMIT;
use sake::win::kernel32::memory_status::{global_memory_status, global_memory_status_ex, status};

/// メモリの状態の関数。
pub static APIS: [Api; 2] = [
    api!(Kernel32, "GlobalMemoryStatus", narrow pure(status) global_memory_status),
    api!(Kernel32, "GlobalMemoryStatusEx", pure(status) global_memory_status_ex),
];
