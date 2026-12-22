//! gdiplus の関数が止める、扱わない使い方。台帳 docs/apis.toml は列挙子の名前で照合する。

cases! {
    /// gdiplus の、扱わない使い方。
    GdiplusCase, Gdiplus {
        DebugCallback = "DebugEventCallback を渡した起動",
        OwnThread = "裏のスレッドを作らせず、呼び元に回させる起動",
        UnmeasuredVersion = "起動できない版に、呼び戻しか裏のスレッドの抑えを付けた起動",
        NotRunning = "起動していないときの終了",
        WatchedThreads = "裏のスレッドの始まりを知らせる DLL か TLS の関数があるプロセスの起動",
        NullToken = "NULL の印の出力先への起動",
        UnknownToken = "起動で渡していないか、もう終えた印の終了",
        TokensRunOut = "印の番号が尽きた",
        UnknownObject = "その種類の物として渡していないか、もう消したポインタ",
        ObjectsRunOut = "渡す物のポインタの番号が尽きた",
        ManyPoints = "写しを確保できるかが空きで決まるほど多い点",
        AnotherBrush = "その種類の筆の関数でない筆 (Windows は筆の外を読み書きする)",
        PresetFactors = "色の並びを持つ筆の係数の読み出し (Windows は NULL の並びを読んで落ちる)",
        NullFormat = "NULL を確かめない関数への NULL の文字の並べ方 (Windows は NULL を読み書きして落ちる)",
        StoppedGeneric = "起きていないときの、共有の文字の並べ方の要求 (Windows は落ちる)",
        NegativeStops = "負の数のタブの位置の読み出し (Windows は出力先の外まで書く)",
        UnknownBlock = "GdipAlloc が渡していないか、もう返したブロックの GdipFree",
        NegativeSize = "幅か高さが負の絵 (Windows は作るが、画素を読むと絵の外を読み書きする)",
        HugeImage = "GDI+ が自分で持てる大きさを超える、呼び元の画素の絵の写しへの書き込み",
        UnknownReturn = "貸し出しで渡していない画素のブロックか、GDI+ に無い色の並びの、GdipBitmapUnlockBits での返却 (Windows は落ちるかヒープを壊す)",
        TextureAttributes = "NULL でない絵の属性を通した絵の筆",
        ReturnOutside = "絵の外まで広げた大きさの、GdipBitmapUnlockBits での返却 (Windows は画素の外へ書く)",
        PaintedDevice = "GDI の DC かウィンドウを描く先にした塗り",
        PathGradientFill = "道のグラデーションの筆での塗り",
        TurnedTexture = "整数の平行移動の他の行列か、一画素でない長さの単位での、絵の筆の塗り",
        NotAnArrow = "矢じりでない線の端への、矢じりの関数 (Windows は別の物の欄を読み書きする)",
    }
}
