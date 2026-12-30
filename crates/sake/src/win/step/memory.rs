//! 処理の関数のゲストのメモリ ([`Memory`]) を、実行の環境につなぐ。

use crate::end::Unsupported;
use sake_winapi::guest::Memory;
use sake_winapi::guest::Painting;
use sake_winapi::step::Halt;

use super::super::Env;
use super::super::env::abi::{self, GuestError};
use crate::end::{Broken, End};
use crate::guest::Va;

mod blocks;

impl Painting for Env<'_> {
    fn drew(&mut self, pixels: u64) {
        Env::drew(self, pixels);
    }
}

impl Memory for Env<'_> {
    fn load(&mut self, process: kome::ProcessId, at: Va, into: &mut [u8]) -> Result<(), Halt> {
        abi::read_into(process, self, at, into).map_err(touched)
    }

    fn store(&mut self, process: kome::ProcessId, at: Va, bytes: &[u8]) -> Result<(), Halt> {
        abi::write_bytes(process, self, at, bytes).map_err(touched)
    }

    fn writable(&mut self, process: kome::ProcessId, at: Va, len: usize) -> Result<(), Halt> {
        abi::probe(process, self, at, len, sake_cpu::exec::Access::Write).map_err(touched)
    }
}

/// メモリに触れて起きた失敗の止まり方。
pub(in crate::win) fn touched(error: GuestError) -> Halt {
    match error {
        GuestError::Fault(fault) => Halt::Fault(fault),
        GuestError::End(End::Limit(resource)) => Halt::Exhausted(resource),
        GuestError::End(End::Broken(broken)) => Halt::Broken(broken),
        GuestError::End(End::Exited { .. } | End::Unsupported(_) | End::BadImage(_) | End::Hung | End::StepLimit | End::Halted | End::Cancelled | End::Host(_)) => {
            Halt::Broken(Broken::State("メモリの読み書きが、障害でも上限でもない訳で終わった"))
        }
    }
}

/// 文脈の関数が終わった訳を、処理の関数の止まり方にする。
pub(in crate::win) fn stopped(end: End) -> Halt {
    match end {
        End::Unsupported(Unsupported::Api { case, .. }) => Halt::Refused(case),
        End::Limit(resource) => Halt::Exhausted(resource),
        End::Broken(broken) => Halt::Broken(broken),
        End::Exited { .. } | End::Unsupported(_) | End::BadImage(_) | End::Hung | End::StepLimit | End::Halted | End::Cancelled | End::Host(_) => {
            Halt::Broken(Broken::State("処理の関数が文脈に頼んだことが、障害でも上限でもない訳で終わった"))
        }
    }
}

/// 関数 `api` が止まった訳を、触れられない番地と実行の終わりに分ける。
///
/// # Errors
///
/// 触れられない番地でなければ、その訳の [`End`]。
pub const fn unfaulted(api: &'static str, halt: Halt) -> Result<sake_cpu::exec::MemFault, End> {
    match halt {
        Halt::Fault(fault) => Ok(fault),
        Halt::Refused(case) => Err(End::Unsupported(Unsupported::Api { api, case })),
        Halt::Exhausted(resource) => Err(End::Limit(resource)),
        Halt::Storage(error) => Err(End::Host(error)),
        Halt::Broken(broken) => Err(End::Broken(broken)),
    }
}
