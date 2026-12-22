//! d3d9 の関数が止める、扱わない使い方。台帳 docs/apis.toml は列挙子の名前で照合する。

cases! {
    /// d3d9 の、扱わない使い方。
    D3d9Case, D3d9 {
        BackBufferIndex = "裏の面の数を超える番号、または 0 でないスワップチェーン",
        BlockType = "D3DSBT_ALL でない状態のブロック",
        BufferUsage = "測っていない使い道か置き場所の頂点バッファ",
        CopyShape = "形・形式・置き場所の測っていない組の GetRenderTargetData",
        DeclarationElement = "測っていない頂点の宣言の要素",
        DeviceBehavior = "測っていない装置の振る舞いの旗",
        DeviceType = "D3DDEVTYPE_HAL でない装置、または 0 番でないアダプター",
        FirstMarker = "D3DPERF_EndEvent より前の D3DPERF_* の関数",
        IdentifierFlags = "測っていない GetAdapterIdentifier の旗",
        LockFlags = "測っていない Lock の旗",
        LockOutside = "面の外か空の矩形の Lock",
        NotFactory = "IDirect3D9 でないオブジェクト",
        NotDevice = "IDirect3DDevice9 でないオブジェクト",
        NotDirect3dObject = "Direct3D 9 のオブジェクトでないポインタ",
        NotSurface = "IDirect3DSurface9 でないオブジェクト",
        NotTexture = "IDirect3DTexture9 でないオブジェクト",
        NotValidator = "IDirect3DShaderValidator9 でないオブジェクト",
        NotVertexBuffer = "IDirect3DVertexBuffer9 でないオブジェクト",
        PlainSurface = "SYSTEMMEM の X8R8G8B8 でない CreateOffscreenPlainSurface",
        PresentParameters = "測っていない D3DPRESENT_PARAMETERS",
        ShaderRule = "規則も誤りも測っていないシェーダーの語か、検査の呼び出しの順",
        SharedHandle = "共有のハンドルを求める資源",
        TargetIndex = "4 を超える番号か、深度の面の無い装置の 4 番の GetRenderTarget",
        TextureFormat = "行の幅を測っていない形式のテクスチャ",
        TextureUsage = "測っていない使い道か置き場所のテクスチャ",
        TransformState = "Direct3D 9 に無い変換の番号",
        UnmeasuredCheck = "Windows で測っていない形式か種類の検査",
        UnreadableArgs = "読めない引数",
        UnwritableOut = "書けない出力先",
        VertexSize = "FVF の頂点一つより短い頂点バッファ",
        WindowMissing = "描く先のウィンドウが無い装置",
    }
}
