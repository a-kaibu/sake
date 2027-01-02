//! ntdll の関数が止める、扱わない使い方。

sake_core::cases! {
    /// ntdll の、扱わない使い方。
    NtdllCase {
        OtherInformationClass = "FileBasicInformation の他の種類の NtSetInformationFile",
        AsynchronousTransfer = "イベント・APC・ByteOffset・Key を渡す NtReadFile・NtWriteFile",
        UnknownStatus = "対応するエラーを測っていない NTSTATUS",
    }
}
