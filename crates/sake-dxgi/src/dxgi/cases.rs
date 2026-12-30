//! dxgi の関数が止める、扱わない使い方。

sake::cases! {
    /// dxgi の、扱わない使い方。
    DxgiCase {
        BadPointer = "読み書きできない番地",
        BufferSurface = "写せる使い方のバッファの IDXGISurface の写し",
        ChainBufferBound = "裏の面を見る見え方の残る鎖の最後の Release",
        ChainDesc = "測っていない組の鎖の説明",
        ChainFormat = "8 ビットずつの 4 つの色でない、画面へ出せる形",
        ChainFullscreen = "全画面",
        ChainOutput = "出力を一つに決めた鎖",
        ChainStretch = "裏の面と寸法の違うウィンドウの中へ伸ばして出す",
        ChainWindow = "無いウィンドウ",
        Direct3d10Interface = "Direct3D 10 のインターフェイスの照会",
        EventHandle = "イベントでないハンドル",
        FrameStatistics = "出力のあるアダプタの鎖の、出した画面の統計",
        LaterBuffer = "二枚目からの裏の面",
        LaterInterface = "Windows 10 以後に足されたインターフェイスの照会",
        ModeFlags = "測っていない旗の GetDisplayModeList",
        ModeFormat = "画面へ出せるかを測っていない形の GetDisplayModeList",
        NotAdapter = "アダプタでないオブジェクト",
        NotChain = "画面へ出す鎖でないオブジェクト",
        NotDevice = "装置でないオブジェクト",
        NotFactory = "工場でないオブジェクト",
        NotObject = "DXGI と Direct3D 11 のオブジェクトでないポインタ",
        PresentFlags = "DXGI_PRESENT_TEST でない旗",
        ResizeFlags = "測っていない旗か裏の面の数の ResizeBuffers",
        VerticalWait = "垂直の帰線を待って出す",
        ViewSurface = "番の多い資源か、違う形の見え方の IDXGISurface の説明",
        ZeroChain = "寸法が 0 の鎖",
    }
}
