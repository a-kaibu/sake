//! CreateNamedPipe と WaitNamedPipe の表の行。処理は [`sake_kernel32_core::pipe::naming`] にある。

use sake::win::api::{Api, api};
use sake::win::kernel32::pipe::naming::{awaiting, naming};
use sake::host::FoldedPath;
use sake::win::args::{Ansi, Wide};
use sake_kernel32_core::pipe::naming::waits::WaitNamedPipe;
use sake_winfiles::pipes::{create_named_pipe_a, create_named_pipe_w};

/// 関数の表。
pub static APIS: [Api; 4] = [
    api!(Kernel32, "CreateNamedPipeA", narrow pure(naming) create_named_pipe_a),
    api!(Kernel32, "CreateNamedPipeW", narrow pure(naming) create_named_pipe_w),
    api!(Kernel32, "WaitNamedPipeA", narrow step(awaiting) WaitNamedPipe<FoldedPath, Ansi>),
    api!(Kernel32, "WaitNamedPipeW", narrow step(awaiting) WaitNamedPipe<FoldedPath, Wide>),
];
