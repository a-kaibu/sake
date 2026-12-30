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
        NotContext = "文脈でないオブジェクト",
        ViewportCount = "16 より多い描く範囲か切り抜き",
        FarViewport = "32769 より大きい描く範囲",
        BadPointer = "読み書きできない番地",
    }
}
