//! パイプの端の関数の表。関数は [`sake_kernel32_core::pipe::calls::ops`] にある。

use sake::host::FoldedPath;
use sake::win::api::{Api, Widths, api};
use sake::win::kernel32::pipe::calls::calls;
use sake_kernel32_core::pipe::calls::ops::{
    ConnectNamedPipe, DisconnectNamedPipe, GetNamedPipeClientProcessId, GetNamedPipeHandleState, GetNamedPipeInfo, GetNamedPipeServerProcessId, SetNamedPipeHandleState, TransactNamedPipe,
};

/// 関数の表。x64 のゲストはまだ呼ばないので 32 ビットだけ。
pub static APIS: [Api; 9] = [
    Api { widths: Widths::Narrow, ..api!(Kernel32, "GetNamedPipeClientProcessId", step(calls) GetNamedPipeClientProcessId<FoldedPath>) },
    Api { widths: Widths::Narrow, ..api!(Kernel32, "GetNamedPipeServerProcessId", step(calls) GetNamedPipeServerProcessId<FoldedPath>) },
    Api { widths: Widths::Narrow, ..api!(Kernel32, "ConnectNamedPipe", step(calls) ConnectNamedPipe<FoldedPath>) },
    Api { widths: Widths::Narrow, ..api!(Kernel32, "DisconnectNamedPipe", step(calls) DisconnectNamedPipe<FoldedPath>) },
    Api { widths: Widths::Narrow, ..api!(Kernel32, "GetNamedPipeHandleStateA", step(calls) GetNamedPipeHandleState<FoldedPath>) },
    Api { widths: Widths::Narrow, ..api!(Kernel32, "GetNamedPipeHandleStateW", step(calls) GetNamedPipeHandleState<FoldedPath>) },
    Api { widths: Widths::Narrow, ..api!(Kernel32, "GetNamedPipeInfo", step(calls) GetNamedPipeInfo<FoldedPath>) },
    Api { widths: Widths::Narrow, ..api!(Kernel32, "SetNamedPipeHandleState", step(calls) SetNamedPipeHandleState<FoldedPath>) },
    Api { widths: Widths::Narrow, ..api!(Kernel32, "TransactNamedPipe", step(calls) TransactNamedPipe<FoldedPath>) },
];
