//! `ptrace` の頼みの番号と旗。

use crate::errno::Errno;
use super::{Events, Layout, Regset};

/// 旗: システムコールの停止に印を付ける。
const SYSGOOD: u64 = 1;
/// 旗: 追う側が終わったら、追われる側を終わらせる。
const EXITKILL: u64 = 0x10_0000;
/// 知らせる出来事の旗。
const EVENTS: u64 = 0x7E;
/// Linux の知る全ての旗 (PTRACE_O_MASK)。
const KNOWN: u64 = 0x30_00FF;

/// 頼まれた旗。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Options {
    /// PTRACE_O_TRACESYSGOOD。
    pub marks_calls: bool,
    /// PTRACE_O_EXITKILL。
    pub kills_on_exit: bool,
    /// PTRACE_O_TRACEFORK などの知らせ。
    pub events: Events,
}

/// 旗の語の読み。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Asked {
    /// この旗にする。
    Options(Options),
    /// Linux にはあるが、sake の知らせない seccomp の旗。
    Unmeasured,
}

impl Options {
    /// 旗の語 `bits` を読む。
    ///
    /// # 契約
    /// - 拒む: Linux の知らないビットがあれば EINVAL
    /// - 後: TRACESYSGOOD、EXITKILL、fork・vfork・clone・exec・vfork の終わり・スレッドの終わりの知らせだけなら旗、他の知るビットがあれば `Unmeasured` @test(sake-linux-core ptrace::tests::unknown_options_are_refused)
    pub const fn parsed(bits: u64) -> Result<Asked, Errno> {
        if bits & !KNOWN != 0 {
            return Err(Errno::Invalid);
        }
        let events = Events::among(bits);
        if bits & !(SYSGOOD | EXITKILL | EVENTS) != 0 {
            return Ok(Asked::Unmeasured);
        }
        Ok(Asked::Options(Options { marks_calls: bits & SYSGOOD != 0, kills_on_exit: bits & EXITKILL != 0, events }))
    }
}

/// 頼みの種類。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Request {
    /// PTRACE_TRACEME。
    TraceMe,
    /// PTRACE_PEEKTEXT・PTRACE_PEEKDATA。
    Peek,
    /// PTRACE_PEEKUSER。
    PeekUser,
    /// PTRACE_POKETEXT・PTRACE_POKEDATA。
    Poke,
    /// PTRACE_POKEUSER。
    PokeUser,
    /// PTRACE_CONT。
    Continue,
    /// PTRACE_KILL。
    Kill,
    /// PTRACE_SINGLESTEP。
    Step,
    /// PTRACE_GETREGS。
    Registers,
    /// PTRACE_SETREGS。
    SetRegisters,
    /// PTRACE_SEIZE。
    Seize,
    /// PTRACE_INTERRUPT。
    Interrupt,
    /// PTRACE_LISTEN。
    Listen,
    /// PTRACE_ATTACH。
    Attach,
    /// PTRACE_DETACH。
    Detach,
    /// PTRACE_SYSCALL。
    Calls,
    /// PTRACE_SETOPTIONS。
    SetOptions,
    /// PTRACE_GETEVENTMSG。
    EventMessage,
    /// PTRACE_GETSIGINFO。
    Information,
    /// PTRACE_SETSIGINFO。
    SetInformation,
    /// PTRACE_PEEKSIGINFO。
    PeekInformation,
    /// PTRACE_GETSIGMASK。
    Mask,
    /// PTRACE_SETSIGMASK。
    SetMask,
    /// PTRACE_GETREGSET。
    RegisterSet,
    /// PTRACE_SETREGSET。
    SetRegisterSet,
    /// PTRACE_GET_SYSCALL_INFO。
    CallInformation,
    /// PTRACE_GETFPREGS・PTRACE_GETFPXREGS。
    Floats(Regset),
    /// PTRACE_SETFPREGS・PTRACE_SETFPXREGS。
    SetFloats(Regset),
    /// その形のプロセスには無い頼み (x86-64 の PTRACE_GETFPXREGS・PTRACE_SETFPXREGS、Arm64 の PEEKUSER・GETREGS などの
    /// x86 だけの頼み)。止まっている相手には EIO。
    Absent,
}

impl Request {
    /// `layout` のプロセスへの、番号 `number` の頼み。
    ///
    /// # 契約
    /// - 拒む: sake の行わない番号は `None`
    /// - 後: 番号の頼み @test(ptrace_behaves_like_linux)
    #[must_use]
    pub const fn numbered(layout: Layout, number: u32) -> Option<Request> {
        if matches!(layout, Layout::X64) {
            // (x86-64 の FPREGS は FXSAVE の形で、FPXREGS は無い)
            match number {
                14 => return Some(Request::Floats(Regset::Extended)),
                15 => return Some(Request::SetFloats(Regset::Extended)),
                18 | 19 => return Some(Request::Absent),
                _ => {}
            }
        }
        // (Arm64 は arch_ptrace が一般の頼みだけを扱う。レジスタは REGSET で読み書きする)
        if matches!(layout, Layout::Arm64) && matches!(number, 3 | 6 | 12..=15 | 18 | 19) {
            return Some(Request::Absent);
        }
        Some(match number {
            0 => Request::TraceMe,
            1 | 2 => Request::Peek,
            3 => Request::PeekUser,
            4 | 5 => Request::Poke,
            6 => Request::PokeUser,
            7 => Request::Continue,
            8 => Request::Kill,
            9 => Request::Step,
            12 => Request::Registers,
            13 => Request::SetRegisters,
            14 => Request::Floats(Regset::Float),
            15 => Request::SetFloats(Regset::Float),
            16 => Request::Attach,
            17 => Request::Detach,
            18 => Request::Floats(Regset::Extended),
            19 => Request::SetFloats(Regset::Extended),
            24 => Request::Calls,
            0x4200 => Request::SetOptions,
            0x4201 => Request::EventMessage,
            0x4202 => Request::Information,
            0x4203 => Request::SetInformation,
            0x4204 => Request::RegisterSet,
            0x4205 => Request::SetRegisterSet,
            0x4209 => Request::PeekInformation,
            0x420A => Request::Mask,
            0x420B => Request::SetMask,
            0x420E => Request::CallInformation,
            0x4206 => Request::Seize,
            0x4207 => Request::Interrupt,
            0x4208 => Request::Listen,
            _ => return None,
        })
    }
}
