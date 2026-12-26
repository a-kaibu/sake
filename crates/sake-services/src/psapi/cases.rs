//! psapi の関数が止める、扱わない使い方。

sake::cases! {
    /// psapi の、扱わない使い方。
    PsapiCase {
        UnwritableMemoryCounters = "書けない受け取り先の GetProcessMemoryInfo (Windows で測っていない)",
        ModulesOfOtherHandle = "自分のプロセスの疑似ハンドルと NULL の他のハンドルの EnumProcessModules (Windows で測っていない)",
        UnwritableModules = "書けない受け取り先の EnumProcessModules (Windows で測っていない)",
    }
}
