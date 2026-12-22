//! d3dcompiler_47 の関数が止める、扱わない使い方。台帳 docs/apis.toml は列挙子の名前で照合する。

cases! {
    /// d3dcompiler_47 の、扱わない使い方。
    D3dcompilerCase, D3dcompiler {
        NotBlob = "ID3DBlob でないポインタ",
        NotReflection = "反映か、その中のオブジェクトでないポインタ",
        BrokenReflection = "区画の外を指す位置か、無い番号の命令か、長さ 0 の宣言のある入れ物の反映 (Windows は確かめずに隣のメモリを読むか、止まらない)",
        SlotsWithoutResources = "反映の情報の無いシェーダーのインターフェイスの数 (Windows は書いていないメモリを返す)",
        WrappedChunk = "大きさが 32 ビットであふれる区画の中身を写す (Windows は読めない所か書けない所まで写し続ける)",
    }
}
