//! i386 の Linux のゲスト (guest/linux/*.c)。x86-64 の Linux では、同じ実行ファイルをそのまま動かして比べられる。

/// 引数を空白で区切って書く。
pub const ECHO: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/linux-echo.elf"));
/// 標準入力を標準出力へ写す。
pub const CAT: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/linux-cat.elf"));
/// 標準入力の行を並べ替える (brk と mmap2)。
pub const SORT: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/linux-sort.elf"));
/// 最初のスタックと、使う人の識別を書く。
pub const STACK: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/linux-stack.elf"));
/// 引数の名前の失敗を一つ起こす。
pub const FAULT: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/linux-fault.elf"));
/// [`FAULT`] と同じで、スタックの印が無い。
pub const FAULT_UNMARKED: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/linux-fault-unmarked.elf"));
/// 引数の名前の読み書きの失敗を一つ試す。
pub const TRANSFER: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/linux-transfer.elf"));
/// 標準入力の操作の並びの通りに、メモリを対応づけて触れる。
pub const MEMORY: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/linux-memory.elf"));
/// [`MEMORY`] と同じで、スタックの印が無い。
pub const MEMORY_UNMARKED: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/linux-memory-unmarked.elf"));
/// 標準入力の操作の並びの通りに、記述子を書き、セグメントレジスタを読み書きする。
pub const SEGMENT: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/linux-segment.elf"));
/// C のランタイムが始めに使うシステムコールの答えを書く (guest/linux/startup.c)。
pub const STARTUP: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/linux-startup.elf"));
/// シグナルの設定と poll を行い、答えを書く (guest/linux/signal.c)。
pub const SIGNAL: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/linux-signal.elf"));
/// glibc が始めに使うシステムコール (乱数・上限・名前・時刻・使う人など) の答えを書く。
pub const RUNTIME: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/linux-runtime.elf"));
/// 引数の名前の fork・wait4 の場面を動かす (guest/linux/process.c)。
pub const PROCESS: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/linux-process.elf"));
/// 引数の名前の、シグナルを関数で受ける場面を動かす (guest/linux/caught.c)。
pub const CAUGHT: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/linux-caught.elf"));
/// 標準入力の一行ずつのシステムコールを呼び、答えを書く (guest/linux/calls.c)。
pub const CALLS: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/linux-calls.elf"));

/// X11 のプロトコルを直に話す GUI アプリ (guest/linux/xwindow.c)。
pub const XWINDOW: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/linux-xwindow.elf"));

/// Arm64 のゲスト (同じ guest/linux/*.c)。Arm の Linux では、同じ実行ファイルをそのまま動かして比べられる。
pub mod arm64 {
    /// [`super::PROCESS`] と同じもの。
    pub const PROCESS: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/linux-arm64-process.elf"));
    /// [`super::ECHO`] と同じもの。
    pub const ECHO: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/linux-arm64-echo.elf"));
    /// [`super::CAT`] と同じもの。
    pub const CAT: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/linux-arm64-cat.elf"));
    /// [`super::SORT`] と同じもの。
    pub const SORT: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/linux-arm64-sort.elf"));
    /// [`super::STACK`] と同じもの。
    pub const STACK: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/linux-arm64-stack.elf"));
    /// [`super::FAULT`] と同じもの。
    pub const FAULT: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/linux-arm64-fault.elf"));
    /// [`super::TRANSFER`] と同じもの。
    pub const TRANSFER: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/linux-arm64-transfer.elf"));
    /// [`super::MEMORY`] と同じもの。
    pub const MEMORY: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/linux-arm64-memory.elf"));
    /// [`super::MEMORY_UNMARKED`] と同じもの。
    pub const MEMORY_UNMARKED: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/linux-arm64-memory-unmarked.elf"));
    /// [`super::STARTUP`] と同じもの。
    pub const STARTUP: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/linux-arm64-startup.elf"));
    /// [`super::SIGNAL`] と同じもの。
    pub const SIGNAL: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/linux-arm64-signal.elf"));
    /// [`super::RUNTIME`] と同じもの。
    pub const RUNTIME: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/linux-arm64-runtime.elf"));
    /// [`super::CALLS`] と同じもの (システムコールの番号と引数は Arm64 のもの)。
    pub const CALLS: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/linux-arm64-calls.elf"));
}
