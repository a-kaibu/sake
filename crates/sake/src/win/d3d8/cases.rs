//! d3d8 の関数が止める、扱わない使い方。台帳 docs/apis.toml は列挙子の名前で照合する。

cases! {
    /// d3d8 の、扱わない使い方。
    D3d8Case, D3d8 {
        BlockToken = "作っていない番号の状態の塊",
        BlockType = "中身を測っていない種類 0 の状態の塊の適用か取り直し、または 3 を超える種類",
        ClearFormat = "X8R8G8B8 か A8R8G8B8 でない描く先の色の Clear",
        ConstantIndex = "定数の数を超えるシェーダーの定数",
        CopyHeld = "Lock している面の写し",
        CopyShape = "写し先より大きい元、または圧縮の塊か深度の面の一部の写し",
        DeviceBehavior = "測っていない装置の振る舞いの旗",
        DrawShader = "頂点シェーダーか画素シェーダーの描画",
        DrawState = "画素を測っていない状態の描画",
        DrawTexture = "画素を測っていない形・段・取り方のテクスチャの描画",
        DrawVertex = "頂点の足りない描画か、測っていない頂点の形",
        FullScreen = "全画面の装置",
        HeldBackBuffer = "裏の面・深度の面・追加のスワップチェーンを持ったままの Reset",
        InfoKind = "GetInfo の無い番号",
        LevelIndex = "在る数を越えるテクスチャの段の Lock",
        PlaneIndex = "測っていない切り取りの面の番号",
        NotDirect3dObject = "Direct3D 8 のオブジェクトでないポインタか、種類の違うオブジェクト",
        PaletteUnset = "据えていないパレットの読み出し",
        PresentFlip = "測っていない表への出し方か、矩形か領域を指す Present",
        PresentStretch = "裏の面と大きさの違う、見えているウィンドウへの Present",
        PrivateObject = "インターフェイスを持つ私有のデータ",
        ShaderHandle = "作っていない番号のシェーダー",
        ShaderSize = "シェーダーの語に足りない大きさの置き場",
        ShaderToken = "測っていない頂点の宣言かシェーダーの語",
        StateNumber = "在る数を超える状態・段・流れ・変換の番号",
        SurfaceShape = "測っていない形式・大きさ・標本の数の面",
        TextureShape = "測っていない使い道・置き場所・大きさのテクスチャ",
        UnmeasuredCheck = "Windows で測っていない形式か種類の検査",
        UnreadableArgs = "読めない引数",
        UnwritableOut = "書けない出力先",
        UpdateShape = "書き換えた所が残る、形の違うテクスチャの間の UpdateTexture",
        WindowMissing = "描く先のウィンドウが無い装置",
    }
}
