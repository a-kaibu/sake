//! comdlg32 の関数が止める、扱わない使い方。台帳 docs/apis.toml は列挙子の名前で照合する。

cases! {
    /// comdlg32 の、扱わない使い方。
    Comdlg32Case, Comdlg32 {
        LongPath = "相対で 256 単位、根のドライブから 259 単位を越える道筋",
        OtherPathForm = "`X:\\` からか相対でない道筋、空か `.` だけの部分か他の `:` のある道筋",
        ShortAnsiTitle = "A の足りない大きさで、終わりの `\\`・`.`・見せない拡張子を除いた名前か、ASCII でない字のある名前",
        UnreadablePath = "読めない道筋",
        UnwritableTitle = "書けない名前の出力先",
    }
}
