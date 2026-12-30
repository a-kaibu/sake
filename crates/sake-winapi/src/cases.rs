//! DLL をまたぐ所の、扱わない使い方。

sake_core::cases! {
    /// プロセスの核 (win 直下) の、扱わない使い方。
    CoreCase {
        InheritFlagNotZeroOrOne = "0 と 1 の他の継承の印",
        MetafileDc = "メタファイルの DC へ描くか問う",
        PseudoHandle = "現在のプロセスまたはスレッドの疑似ハンドル",
        SecurityDescriptorGiven = "セキュリティ記述子の指定",
        UnreadableSecurityAttributes = "読めないセキュリティ属性",
    }
}
