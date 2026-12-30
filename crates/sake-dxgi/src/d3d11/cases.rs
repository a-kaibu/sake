//! d3d11 の関数が止める、扱わない使い方。

sake::cases! {
    /// d3d11 の、扱わない使い方。
    D3d11Case {
        BadPointer = "読み書きできない番地",
        ContextState = "装置の状態の物でないポインタ",
        ContextStateOfTen = "Direct3D 10 の装置で作った状態の物の入れ替え",
        CreationFlags = "測っていない組の装置の旗",
        DrawSampler = "答えを確かめていない標本の取り方で描く",
        DrawStages = "頂点と画素のどちらかのシェーダが無いか、他の段・流し出す先・数える問い合わせ・述語のある描画",
        DrawState = "答えを確かめていない混ぜ方・試し方・塗り方・描く範囲で描く",
        DrawTarget = "答えを確かめていない描く先か深さに描く",
        DrawTexture = "答えを確かめていない形か次元の資源を標本して描く",
        DrawVertices = "答えを確かめていないつなぎ方・番号・頂点の要素で描く",
        DriverType = "測っていない描画器の種類",
        FeatureLevel = "測っていない能力の段",
        MapFlags = "STAGING の資源の、待たない写し",
        NotHeld = "持っていない錠を出る ID3D10Multithread::Leave (実機の答えは確かめていない)",
        TooDeep = "2^32 回重ねる ID3D10Multithread::Enter",
        NotResource = "資源でないオブジェクト",
        NullOut = "装置も文脈も鎖の説明も無く、鎖の出力先だけがある",
        HugeChain = "大きさの尽きた鎖と装置",
        OutsideResource = "資源の外へ出る箱",
        ShaderCode = "答えを確かめていない命令のあるシェーダで描く",
        SharedKind = "NT ハンドルの共有の資源のハンドル",
        KeyedUnheld = "錠を持たない錠付きの資源を、答えを確かめていない使い方で使う",
        ComputeView = "シェーダーの宣言と違う形の、計算の段のバッファの見え方",
        CountDestination = "バッファでない行き先への CopyStructureCount",
        DispatchSize = "どれかの向きが 65535 より多い Dispatch",
        DispatchArguments = "旗の無いバッファや 4 の倍数でない位置やバッファの外からの DispatchIndirect",
        SubresourceClosed = "番地を渡さない Map で開いていない番の WriteToSubresource か ReadFromSubresource (実機は落ちる)",
    }
}
