//! X3DAudio の関数が止める、扱わない使い方。台帳 docs/apis.toml は列挙子の名前で照合する。

cases! {
    /// X3DAudio の、扱わない使い方。
    X3daudioCase, X3daudio {
        HugeAngle = "三角関数の範囲を越える大きさの角 (チャンネルの方位・内側の角・円錐の角)",
        MaskedOff = "隠していない浮動小数点の例外",
    }
}
