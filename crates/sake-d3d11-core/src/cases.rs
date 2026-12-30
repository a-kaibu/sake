//! Direct3D 11 の処理の関数が止める、扱わない使い方。

sake_core::cases! {
    /// d3d11-core の、扱わない使い方。
    D3d11CoreCase {
        ShaderModel = "5.0 より新しい版のシェーダ",
        QueryFlags = "旗のある問い合わせ",
        FeatureLevel = "測っていない能力の段",
        NotDevice = "装置でないオブジェクト",
        BufferFlags = "測っていないバッファの旗",
        TextureFlags = "測っていないテクスチャの旗",
        VideoFormat = "画素の単位の無い形のテクスチャ",
        HugeTexture = "一辺が 16385 より長いテクスチャ",
        SharedExponent = "R9G9B9E5_SHAREDEXP のバッファの見え方 (実機の描画器が落ちる)",
        LayoutElements = "測っていない頂点の並び (同じ意味が二つ・同じ口で違う進み方・32 より多い要素)",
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
        OutsideSlots = "段の持つ口の外の番号",
        HalfRange = "定数の見せる範囲の、最初と数の片方だけの NULL",
        BufferBind = "口の種類の旗の無いバッファ",
        ClassLinkage = "シェーダのクラスの結び付き",
        NotShader = "段の合うシェーダか頂点の並びでないオブジェクト",
        TargetCount = "8 より多い描く先",
        ReadOnlyDepth = "書くのを止めた深さの見え方",
        KeyedUnheld = "錠を持たない錠付きの資源を、答えを確かめていない使い方で使う",
    }
}
