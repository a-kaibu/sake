//! d3dcompiler_47 の関数が止める、扱わない使い方。台帳 docs/apis.toml は列挙子の名前で照合する。

cases! {
    /// d3dcompiler_47 の、扱わない使い方。
    D3dcompilerCase, D3dcompiler {
        NotBlob = "ID3DBlob でないポインタ",
        WrappedChunk = "大きさが 32 ビットであふれる区画の中身を写す (Windows は読めない所か書けない所まで写し続ける)",
    }
}
