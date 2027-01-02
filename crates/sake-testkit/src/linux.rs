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
/// 引数の名前の seccomp の場面を動かす (guest/linux/seccomp.c)。
pub const SECCOMP: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/linux-seccomp.elf"));
/// 引数の名前のハードウェアのブレークポイントと監視点の場面を動かす (guest/linux/watchpoint.c)。
pub const WATCHPOINT: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/linux-watchpoint.elf"));
/// 引数の名前の `/proc/<番号>/mem` の場面を動かす (guest/linux/procmem.c)。
pub const PROC_MEMORY: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/linux-procmem.elf"));
/// 引数の名前の `/proc/self/smaps` の場面を動かす (guest/linux/smaps.c)。
pub const SIZED_MAPS: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/linux-smaps.elf"));
/// 引数の名前の `O_ASYNC` の知らせの場面を動かす (guest/linux/sigio.c)。
pub const ASYNC_SIGNALS: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/linux-sigio.elf"));
/// 引数の名前の ptrace の場面を動かす (guest/linux/ptrace.c)。
pub const PTRACE: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/linux-ptrace.elf"));
/// 引数の名前の、シグナルを関数で受ける場面を動かす (guest/linux/caught.c)。
pub const CAUGHT: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/linux-caught.elf"));
/// 標準入力の一行ずつのシステムコールを呼び、答えを書く (guest/linux/calls.c)。
pub const CALLS: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/linux-calls.elf"));

/// ファイルの mmap の場面を動かす (guest/linux/mapped.c)。
pub const MAPPED: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/linux-mapped.elf"));
/// X11 のプロトコルを直に話す GUI アプリ (guest/linux/xwindow.c)。
pub const XWINDOW: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/linux-xwindow.elf"));
/// アクセシビリティ (AT-SPI) で部品を知らせる GUI アプリ (guest/linux/atspi.c)。
pub const ATSPI: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/linux-atspi.elf"));

pub use sake_guestbuild::linux::LOADER_PLACE;

/// `exe` の PT_INTERP の場所取り ([`LOADER_PLACE`]) を、`name` に書き換えたもの。場所取りが無いか、`name` が入らなければ `None`。
#[must_use]
pub fn interpreted(exe: &[u8], name: &str) -> Option<Vec<u8>> {
    let place = LOADER_PLACE.as_bytes();
    let at = exe.windows(place.len()).position(|part| part == place).filter(|_| name.len() < place.len())?;
    let mut changed = exe.to_vec();
    let filled = name.bytes().chain(std::iter::repeat(0)).take(place.len());
    changed.iter_mut().skip(at).zip(filled).for_each(|(byte, value)| *byte = value);
    Some(changed)
}
/// 番地の決まっていない動的リンカの役 (guest/linux/loader.c)。
pub const LOADER: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/linux-loader.elf"));
/// 番地の決まっていない、動的リンカを使う実行ファイル (guest/linux/dynamic.c)。
pub const DYNAMIC: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/linux-dynamic.elf"));
/// [`DYNAMIC`] と同じもので、動的リンカを使わないもの (static PIE)。
pub const STATIC_PIE: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/linux-static-pie.elf"));

/// Arm64 のゲスト (同じ guest/linux/*.c)。Arm の Linux では、同じ実行ファイルをそのまま動かして比べられる。
pub mod arm64 {
    /// [`super::LOADER`] と同じもの。
    pub const LOADER: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/linux-arm64-loader.elf"));
    /// [`super::DYNAMIC`] と同じもの。
    pub const DYNAMIC: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/linux-arm64-dynamic.elf"));
    /// [`super::STATIC_PIE`] と同じもの。
    pub const STATIC_PIE: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/linux-arm64-static-pie.elf"));
    /// [`super::PROCESS`] と同じもの。
    pub const PROCESS: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/linux-arm64-process.elf"));
    /// [`super::ECHO`] と同じもの。
    pub const ECHO: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/linux-arm64-echo.elf"));
    /// [`super::CAT`] と同じもの。
    pub const CAT: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/linux-arm64-cat.elf"));
    /// シグナルを関数で受けて、枠の中身と戻った後の状態を書く。
    pub const CAUGHT: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/linux-arm64-caught.elf"));
    /// seccomp の場面。
    pub const SECCOMP: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/linux-arm64-seccomp.elf"));
    /// 引数の名前のハードウェアのブレークポイントと監視点の場面を動かす (guest/linux/watchpointarm.c)。
    pub const WATCHPOINT: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/linux-arm64-watchpoint.elf"));
    /// ptrace の場面。
    pub const PTRACE: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/linux-arm64-ptrace.elf"));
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

/// x86-64 の Linux のゲスト。i386 のものと同じ元の、x86-64 の実行ファイル。
pub mod x64 {
    /// [`super::PROCESS`] の x86-64 の実行ファイル。
    pub const PROCESS: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/linux-x64-process.elf"));
    /// 引数の名前の seccomp の場面を動かす (guest/linux/seccomp.c)。
    pub const SECCOMP: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/linux-x64-seccomp.elf"));
    /// [`super::PROC_MEMORY`] の x86-64 の実行ファイル。
    pub const PROC_MEMORY: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/linux-x64-procmem.elf"));
    /// [`super::SIZED_MAPS`] の x86-64 の実行ファイル。
    pub const SIZED_MAPS: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/linux-x64-smaps.elf"));
    /// [`super::ASYNC_SIGNALS`] の x86-64 の実行ファイル。
    pub const ASYNC_SIGNALS: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/linux-x64-sigio.elf"));
    /// [`super::WATCHPOINT`] の x86-64 の実行ファイル。
    pub const WATCHPOINT: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/linux-x64-watchpoint.elf"));
    /// 引数の名前の ptrace の場面を動かす (guest/linux/ptrace.c)。
    pub const PTRACE: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/linux-x64-ptrace.elf"));
    /// [`super::ECHO`] の x86-64 の実行ファイル。
    pub const ECHO: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/linux-x64-echo.elf"));
    /// [`super::CAT`] の x86-64 の実行ファイル。
    pub const CAT: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/linux-x64-cat.elf"));
    /// [`super::SORT`] の x86-64 の実行ファイル。
    pub const SORT: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/linux-x64-sort.elf"));
    /// [`super::STACK`] の x86-64 の実行ファイル。
    pub const STACK: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/linux-x64-stack.elf"));
    /// [`super::FAULT`] の x86-64 の実行ファイル。
    pub const FAULT: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/linux-x64-fault.elf"));
    /// [`super::TRANSFER`] の x86-64 の実行ファイル。
    pub const TRANSFER: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/linux-x64-transfer.elf"));
    /// [`super::MEMORY`] の x86-64 の実行ファイル。
    pub const MEMORY: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/linux-x64-memory.elf"));
    /// [`super::MEMORY_UNMARKED`] の x86-64 の実行ファイル。
    pub const MEMORY_UNMARKED: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/linux-x64-memory-unmarked.elf"));
    /// [`super::STARTUP`] の x86-64 の実行ファイル。
    pub const STARTUP: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/linux-x64-startup.elf"));
    /// [`super::RUNTIME`] の x86-64 の実行ファイル。
    pub const RUNTIME: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/linux-x64-runtime.elf"));
    /// [`super::CALLS`] の x86-64 の実行ファイル。
    pub const CALLS: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/linux-x64-calls.elf"));
    /// [`super::LOADER`] と同じもの。
    pub const LOADER: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/linux-x64-loader.elf"));
    /// [`super::DYNAMIC`] と同じもの。
    pub const DYNAMIC: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/linux-x64-dynamic.elf"));
    /// [`super::STATIC_PIE`] と同じもの。
    pub const STATIC_PIE: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/linux-x64-static-pie.elf"));
    /// シグナルを関数で受ける x86-64 の場面を動かす (guest/linux/caught64.c)。
    pub const CAUGHT: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/linux-x64-caught.elf"));
}
