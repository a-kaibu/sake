//! CreateNamedPipeA と CreateNamedPipeW の表の行。処理は [`sake_kernel32_core::pipe::naming`] にある。

use sake::host::FoldedPath;
use sake::win::api::{Api, api};
use sake::win::kernel32::pipe::naming::naming;
use sake_kernel32_core::pipe::naming::{create_named_pipe_a, create_named_pipe_w};

/// 関数の表。
pub static APIS: [Api; 2] = [api!(Kernel32, "CreateNamedPipeA", narrow pure(naming) create_named_pipe_a::<FoldedPath>), api!(Kernel32, "CreateNamedPipeW", narrow pure(naming) create_named_pipe_w::<FoldedPath>)];
