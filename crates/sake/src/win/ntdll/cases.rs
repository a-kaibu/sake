//! ntdll の関数が止める、扱わない使い方。

cases! {
    /// ntdll の、扱わない使い方。
    NtdllCase {
        AsynchronousTransfer = "イベント・APC・ByteOffset・Key を渡す NtReadFile・NtWriteFile",
        UnknownStatus = "対応するエラーを測っていない NTSTATUS",
    }
}
