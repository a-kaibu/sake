//! sake-testkit で作る Linux のゲスト。照合の試験もこの一覧を使う。

use crate::{Interpreter, LinuxCpu, StackMark};

/// Linux のゲスト (guest/linux/<名前>.c) と、作る実行ファイルの名前と印。
pub const GUESTS: [(LinuxCpu, &str, &str, StackMark); 51] = [
    (LinuxCpu::I386, "mapped", "mapped", StackMark::Data),
    (LinuxCpu::I386, "xwindow", "xwindow", StackMark::Data),
    (LinuxCpu::I386, "atspi", "atspi", StackMark::Data),
    (LinuxCpu::I386, "echo", "echo", StackMark::Data),
    (LinuxCpu::I386, "cat", "cat", StackMark::Data),
    (LinuxCpu::I386, "sort", "sort", StackMark::Data),
    (LinuxCpu::I386, "stack", "stack", StackMark::Data),
    (LinuxCpu::I386, "fault", "fault", StackMark::Data),
    (LinuxCpu::I386, "fault", "fault-unmarked", StackMark::Absent),
    (LinuxCpu::I386, "transfer", "transfer", StackMark::Data),
    (LinuxCpu::I386, "memory", "memory", StackMark::Data),
    (LinuxCpu::I386, "memory", "memory-unmarked", StackMark::Absent),
    (LinuxCpu::I386, "segment", "segment", StackMark::Data),
    (LinuxCpu::I386, "startup", "startup", StackMark::Data),
    (LinuxCpu::I386, "signal", "signal", StackMark::Data),
    (LinuxCpu::I386, "runtime", "runtime", StackMark::Data),
    (LinuxCpu::I386, "calls", "calls", StackMark::Data),
    (LinuxCpu::I386, "process", "process", StackMark::Data),
    (LinuxCpu::I386, "ptrace", "ptrace", StackMark::Data),
    (LinuxCpu::I386, "seccomp", "seccomp", StackMark::Data),
    (LinuxCpu::I386, "caught", "caught", StackMark::Data),
    (LinuxCpu::Arm64, "echo", "arm64-echo", StackMark::Data),
    (LinuxCpu::Arm64, "cat", "arm64-cat", StackMark::Data),
    (LinuxCpu::Arm64, "sort", "arm64-sort", StackMark::Data),
    (LinuxCpu::Arm64, "stack", "arm64-stack", StackMark::Data),
    (LinuxCpu::Arm64, "fault", "arm64-fault", StackMark::Data),
    (LinuxCpu::Arm64, "transfer", "arm64-transfer", StackMark::Data),
    (LinuxCpu::Arm64, "memory", "arm64-memory", StackMark::Data),
    (LinuxCpu::Arm64, "startup", "arm64-startup", StackMark::Data),
    (LinuxCpu::Arm64, "signal", "arm64-signal", StackMark::Data),
    (LinuxCpu::Arm64, "runtime", "arm64-runtime", StackMark::Data),
    (LinuxCpu::Arm64, "caughtarm", "arm64-caught", StackMark::Data),
    (LinuxCpu::Arm64, "ptracearm", "arm64-ptrace", StackMark::Data),
    (LinuxCpu::Arm64, "seccomp", "arm64-seccomp", StackMark::Data),
    (LinuxCpu::Arm64, "calls", "arm64-calls", StackMark::Data),
    (LinuxCpu::Arm64, "process", "arm64-process", StackMark::Data),
    (LinuxCpu::Arm64, "memory", "arm64-memory-unmarked", StackMark::Absent),
    (LinuxCpu::X64, "ptrace", "x64-ptrace", StackMark::Data),
    (LinuxCpu::X64, "seccomp", "x64-seccomp", StackMark::Data),
    (LinuxCpu::X64, "echo", "x64-echo", StackMark::Data),
    (LinuxCpu::X64, "cat", "x64-cat", StackMark::Data),
    (LinuxCpu::X64, "sort", "x64-sort", StackMark::Data),
    (LinuxCpu::X64, "stack", "x64-stack", StackMark::Data),
    (LinuxCpu::X64, "fault", "x64-fault", StackMark::Data),
    (LinuxCpu::X64, "transfer", "x64-transfer", StackMark::Data),
    (LinuxCpu::X64, "memory", "x64-memory", StackMark::Data),
    (LinuxCpu::X64, "startup", "x64-startup", StackMark::Data),
    (LinuxCpu::X64, "runtime", "x64-runtime", StackMark::Data),
    (LinuxCpu::X64, "memory", "x64-memory-unmarked", StackMark::Absent),
    (LinuxCpu::X64, "calls", "x64-calls", StackMark::Data),
    (LinuxCpu::X64, "caught64", "x64-caught", StackMark::Data),
];

/// PT_INTERP に置く、動的リンカの名前の場所取り。試験が置いた所の名前に書き換える。
pub const LOADER_PLACE: &str = "/sake-loader-place-------------------------------------------------------------------------------";

/// 番地の決まっていない Linux のゲストと、作る実行ファイルの名前と動的リンカ。
pub const RELATIVE: [(LinuxCpu, &str, &str, Interpreter<'static>); 9] = [
    (LinuxCpu::I386, "loader", "loader", Interpreter::Absent),
    (LinuxCpu::I386, "dynamic", "dynamic", Interpreter::Named(LOADER_PLACE)),
    (LinuxCpu::I386, "dynamic", "static-pie", Interpreter::Absent),
    (LinuxCpu::Arm64, "loader", "arm64-loader", Interpreter::Absent),
    (LinuxCpu::Arm64, "dynamic", "arm64-dynamic", Interpreter::Named(LOADER_PLACE)),
    (LinuxCpu::Arm64, "dynamic", "arm64-static-pie", Interpreter::Absent),
    (LinuxCpu::X64, "loader", "x64-loader", Interpreter::Absent),
    (LinuxCpu::X64, "dynamic", "x64-dynamic", Interpreter::Named(LOADER_PLACE)),
    (LinuxCpu::X64, "dynamic", "x64-static-pie", Interpreter::Absent),
];
