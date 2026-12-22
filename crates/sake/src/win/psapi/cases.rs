//! psapi の関数が止める、扱わない使い方。台帳 docs/apis.toml は列挙子の名前で照合する。

cases! {
    /// psapi の、扱わない使い方。
    PsapiCase, Psapi {
        ModulesOfOtherHandle = "自分のプロセスの疑似ハンドルと NULL の他のハンドルの EnumProcessModules (Windows で測っていない)",
        UnwritableModules = "書けない受け取り先の EnumProcessModules (Windows で測っていない)",
    }
}
