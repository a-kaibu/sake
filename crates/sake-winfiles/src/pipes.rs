//! ホストの道筋の名前を鍵にする、パイプを作る関数。処理は [`sake_kernel32_core::pipe::naming`] にある。

use sake_host::FoldedPath;
use sake_kernel32_core::pipe::naming::{self, Naming, NewPipe};
use sake_winapi::args::DataLength;
use sake_winapi::portable::{HandleOut, SecurityIn};
use sake_winapi::step::{Answer, Halt};

/// 道筋の名前を鍵にするパイプの状態。
pub trait PathNaming: Naming<FoldedPath> {}

impl<S: Naming<FoldedPath> + ?Sized> PathNaming for S {}

/// `CreateNamedPipeA` ([`naming::create_named_pipe_a`])。
///
/// # Errors
///
/// 処理の関数の止まり方。
pub fn create_named_pipe_a(state: &mut dyn PathNaming, args: NewPipe) -> Result<Answer, Halt> {
    naming::create_named_pipe_a(state, args)
}

/// `CreateNamedPipeW` ([`naming::create_named_pipe_w`])。
///
/// # Errors
///
/// 処理の関数の止まり方。
pub fn create_named_pipe_w(state: &mut dyn PathNaming, args: NewPipe) -> Result<Answer, Halt> {
    naming::create_named_pipe_w(state, args)
}

/// `CreatePipe` ([`naming::create_pipe`])。
///
/// # Errors
///
/// 処理の関数の止まり方。
pub fn create_pipe(state: &mut dyn PathNaming, args: (HandleOut, HandleOut, SecurityIn, DataLength)) -> Result<Answer, Halt> {
    naming::create_pipe(state, args)
}
