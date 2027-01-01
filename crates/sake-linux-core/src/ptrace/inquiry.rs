//! PTRACE_GETREGSET と PTRACE_SETREGSET の頼みと、PTRACE_GET_SYSCALL_INFO の答えの形。

use crate::errno::Errno;

/// 一般のレジスタの組 (NT_PRSTATUS)。
const GENERAL: u32 = 1;
/// i386 の Linux が持つ、他の組 (NT_PRFPREG・NT_386_TLS・NT_386_IOPERM・NT_X86_XSTATE・NT_PRXFPREG)。
const OTHERS: [u32; 5] = [2, 0x200, 0x201, 0x202, 0x46E6_2B7F];
/// 組の中の、一つのレジスタのバイト数。
const SLOT: u64 = 4;

/// 頼まれたレジスタの組。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Regset {
    /// `struct user_regs_struct`。
    General,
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

/// `wanted` の組を読み書きするときの、組と写すバイト数。`size` は一般の組のバイト数。
///
/// # 契約
/// - 拒む: Linux の知らない番号と、レジスタの区切りでない長さは EINVAL
/// - 後: 写すのは `length` と `size` の小さい方 @test(sake-linux-core ptrace::tests::register_sets_are_bounded)
pub fn register_set(wanted: Range, size: usize) -> Result<(Regset, usize), Errno> {
    let Range { kind, length } = wanted;
    let Ok(kind) = u32::try_from(kind) else { return Err(Errno::Invalid) };
    if OTHERS.contains(&kind) {
        return Ok((Regset::Unmeasured, 0));
    }
    if kind != GENERAL || !length.is_multiple_of(SLOT) {
        return Err(Errno::Invalid);
    }
    let copied = match usize::try_from(length) {
        Ok(length) => length.min(size),
        // (番地の幅に収まらない長さは、組より長い)
        Err(std::num::TryFromIntError { .. }) => size,
    };
    Ok((Regset::General, copied))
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
}

/// 失敗の戻り値の下限 (-MAX_ERRNO)。
const LOWEST_ERROR: i64 = -4095;

/// `struct ptrace_syscall_info`。長さは様子の欄の終わりまで。
///
/// # 契約
/// - 後: 様子の番号 (無し 0、入り 1、出 2)、`place` の欄、様子の欄 @test(sake-linux-core ptrace::tests::calls_are_described)
#[must_use]
pub fn described(place: Place, called: Called) -> Vec<u8> {
    let Place { architecture, instruction, stack } = place;
    let operation: u8 = match called {
        Called::None => 0,
        Called::Entry { .. } => 1,
        Called::Exit { .. } => 2,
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
        Called::Exit { value } => {
            bytes.extend(value.to_le_bytes());
            bytes.push(u8::from((LOWEST_ERROR..0).contains(&value)));
        }
    }
    bytes
}
