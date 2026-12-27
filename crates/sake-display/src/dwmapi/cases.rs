//! dwmapi の関数が止める、扱わない使い方。

sake::cases! {
    /// dwmapi の、扱わない使い方。
    DwmapiCase {
        UnwritableReceiver = "書けない受け取り先",
        UnreadableValue = "読めない属性の値",
        UnmeasuredAttribute = "実機で測っていない番号の属性",
    }
}
