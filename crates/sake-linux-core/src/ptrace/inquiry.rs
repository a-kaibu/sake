//! PTRACE_GETREGSET と PTRACE_SETREGSET の頼みと、PTRACE_GET_SYSCALL_INFO の答えの形。

use crate::errno::Errno;
use super::Layout;
use super::arm_hardware::IMAGE_BYTES;

/// 一般のレジスタの組 (NT_PRSTATUS)。
const GENERAL: u32 = 1;
/// x87 の組 (NT_PRFPREG)。
const FLOAT: u32 = 2;
/// x87 と SSE の組 (NT_PRXFPREG)。
const EXTENDED: u32 = 0x46E6_2B7F;
/// XSAVE の組 (NT_X86_XSTATE)。区切りは 8 バイト。
const STATE: u32 = 0x202;
/// i386 のスレッドの局所の場所の組 (NT_386_TLS)。
const THREAD_LOCAL: u32 = 0x200;
/// 入出力の許可の組 (NT_386_IOPERM)。
const PORTS: u32 = 0x201;
/// Arm64 のスレッドの局所の場所の組 (NT_ARM_TLS)。
const ARM_TLS: u32 = 0x401;
/// Arm64 のハードウェアのブレークポイントと監視点の組 (NT_ARM_HW_BREAK と NT_ARM_HW_WATCH)。
const ARM_BREAKPOINTS: u32 = 0x402;
const ARM_WATCHPOINTS: u32 = 0x403;
/// Arm64 の呼び出しの番号の組 (NT_ARM_SYSTEM_CALL)。
const ARM_SYSTEM_CALL: u32 = 0x404;
/// Arm64 の FPSIMD の組の像 (struct user_fpsimd_state) のバイト数。
const SIMD_BYTES: usize = 528;
/// `tpidr_el0` と `tpidr2_el0`。
const TLS_BYTES: usize = 16;
/// 呼び出しの番号 (int)。
const NUMBER_BYTES: usize = 4;
/// 組の中の、一つのレジスタのバイト数。
const SLOT: u64 = 4;
/// x86-64 の組と XSAVE の組の区切りのバイト数。
const WIDE_SLOT: u64 = 8;
/// FNSAVE の形のバイト数。
const FLOAT_BYTES: usize = 108;
/// FXSAVE の形のバイト数。
const EXTENDED_BYTES: usize = 512;

/// 頼まれたレジスタの組。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Regset {
    /// `struct user_regs_struct`。
    General,
    /// i386 の `struct user_i387_struct` (FNSAVE の形) と、Arm64 の `struct user_fpsimd_state`。
    Float,
    /// i386 の `struct user_fpxregs_struct` と x86-64 の `struct user_fpregs_struct` (FXSAVE の形)。
    Extended,
    /// Arm64 の `tpidr_el0` と `tpidr2_el0`。
    ThreadLocal,
    /// Arm64 の呼び出しの番号。
    CallNumber,
    /// Arm64 のハードウェアのブレークポイントの組。
    Breakpoints,
    /// Arm64 のハードウェアの監視点の組。
    Watchpoints,
    /// Linux にはあるが、sake の読み書きしない組。
    Unmeasured,
}

/// レジスタの組の頼み。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Range {
    /// 組の番号。
    pub kind: u64,
    /// `struct iovec` の長さ。
    pub length: u64,
}

/// `layout` のプロセスの `wanted` の組を読み書きするときの、組と写すバイト数。`general` は一般の組のバイト数。
///
/// # 契約
/// - 拒む: Linux の知らない番号と、レジスタの区切りでない長さは EINVAL (Arm64 の SVE・PAC など、その機能の無い CPU の組も)、XSAVE の無い x86 の XSAVE の組は ENODEV、x86-64 の入出力の許可の組は ENXIO
/// - 後: 写すのは `length` と組の大きさの小さい方 @test(sake-linux-core ptrace::tests::register_sets_are_bounded) @test(sake-linux-core ptrace::tests::arm_register_sets_are_bounded)
pub fn register_set(layout: Layout, wanted: Range, general: usize) -> Result<(Regset, usize), Errno> {
    let Range { kind, length } = wanted;
    let Ok(kind) = u32::try_from(kind) else { return Err(Errno::Invalid) };
    let (set, size, slot) = match (layout, kind) {
        (Layout::I386, THREAD_LOCAL | PORTS) => return Ok((Regset::Unmeasured, 0)),
        (Layout::Arm64, ARM_BREAKPOINTS) => (Regset::Breakpoints, IMAGE_BYTES, SLOT),
        (Layout::Arm64, ARM_WATCHPOINTS) => (Regset::Watchpoints, IMAGE_BYTES, SLOT),
        // (入出力の許可を持つプロセスは無い)
        (Layout::X64, PORTS) => return Err(Errno::NothingThere),
        (Layout::I386, GENERAL) => (Regset::General, general, SLOT),
        (Layout::I386, FLOAT) => (Regset::Float, FLOAT_BYTES, SLOT),
        (Layout::I386, EXTENDED) => (Regset::Extended, EXTENDED_BYTES, SLOT),
        (Layout::X64 | Layout::Arm64, GENERAL) => (Regset::General, general, WIDE_SLOT),
        (Layout::X64, FLOAT) => (Regset::Extended, EXTENDED_BYTES, WIDE_SLOT),
        (Layout::Arm64, FLOAT) => (Regset::Float, SIMD_BYTES, SLOT),
        (Layout::Arm64, ARM_TLS) => (Regset::ThreadLocal, TLS_BYTES, WIDE_SLOT),
        (Layout::Arm64, ARM_SYSTEM_CALL) => (Regset::CallNumber, NUMBER_BYTES, SLOT),
        (Layout::I386 | Layout::X64, STATE) => (Regset::Unmeasured, 0, WIDE_SLOT),
        _ => return Err(Errno::Invalid),
    };
    if !length.is_multiple_of(slot) {
        return Err(Errno::Invalid);
    }
    // (sake の CPU に XSAVE は無い)
    if kind == STATE {
        return Err(Errno::NoDevice);
    }
    let copied = match usize::try_from(length) {
        Ok(length) => length.min(size),
        // (番地の幅に収まらない長さは、組より長い)
        Err(std::num::TryFromIntError { .. }) => size,
    };
    Ok((set, copied))
}

/// 止まった所の CPU の番地。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Place {
    /// AUDIT_ARCH の番号。
    pub architecture: u32,
    /// 命令の番地。
    pub instruction: u64,
    /// スタックの番地。
    pub stack: u64,
}

/// 止まった所の、システムコールの様子。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Called {
    /// システムコールの停止でないか、PTRACE_O_TRACESYSGOOD が無い。
    None,
    /// 入り。
    Entry {
        /// 呼び出しの番号。
        number: u64,
        /// 引数。
        arguments: [u64; 6],
    },
    /// 出。
    Exit {
        /// 戻り値 (符号を広げたもの)。
        value: i64,
    },
    /// seccomp の知らせ。
    Seccomp {
        /// 呼び出しの番号。
        number: u64,
        /// 引数。
        arguments: [u64; 6],
        /// 濾過の返した値 (SECCOMP_RET_DATA)。
        data: u32,
    },
}

/// 失敗の戻り値の下限 (-MAX_ERRNO)。
const LOWEST_ERROR: i64 = -4095;

/// `struct ptrace_syscall_info`。長さは様子の欄の終わりまで。
///
/// # 契約
/// - 後: 様子の番号 (無し 0、入り 1、出 2、seccomp 3)、`place` の欄、様子の欄 @test(sake-linux-core ptrace::tests::calls_are_described)
#[must_use]
pub fn described(place: Place, called: Called) -> Vec<u8> {
    let Place { architecture, instruction, stack } = place;
    let operation: u8 = match called {
        Called::None => 0,
        Called::Entry { .. } => 1,
        Called::Exit { .. } => 2,
        Called::Seccomp { .. } => 3,
    };
    let mut bytes = vec![operation, 0, 0, 0];
    bytes.extend(architecture.to_le_bytes());
    bytes.extend(instruction.to_le_bytes());
    bytes.extend(stack.to_le_bytes());
    match called {
        Called::None => {}
        Called::Entry { number, arguments } => {
            bytes.extend(number.to_le_bytes());
            for argument in arguments {
                bytes.extend(argument.to_le_bytes());
            }
        }
        Called::Seccomp { number, arguments, data } => {
            bytes.extend(number.to_le_bytes());
            for argument in arguments {
                bytes.extend(argument.to_le_bytes());
            }
            bytes.extend(data.to_le_bytes());
        }
        Called::Exit { value } => {
            bytes.extend(value.to_le_bytes());
            bytes.push(u8::from((LOWEST_ERROR..0).contains(&value)));
        }
    }
    bytes
}
