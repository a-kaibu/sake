//! Direct3D 11 の処理の関数が止める、扱わない使い方。

sake_core::cases! {
    /// d3d11-core の、扱わない使い方。
    D3d11CoreCase {
        NotObject = "DXGI と Direct3D 11 のオブジェクトでないポインタ",
        NotState = "種類の合う状態でないオブジェクト",
        NotQuery = "問い合わせでないオブジェクト",
        NotView = "種類の合う見え方でないオブジェクト",
        NotInstance = "シェーダのクラスの結び付き",
        NotResource = "資源でないオブジェクト",
        BufferUsage = "鎖の裏の面の使い道",
    }
}
