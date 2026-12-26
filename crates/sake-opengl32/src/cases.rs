//! opengl32 の関数が止める、扱わない使い方。

sake::cases! {
    /// opengl32 の、扱わない使い方。
    Opengl32Case {
        ContextOfOtherSurface = "ウィンドウの DC で作った文脈をメモリ DC で、またはメモリ DC で作った文脈をウィンドウの DC で使う",
        CopyFromUnusedContext = "一度も今のものにしていない文脈からの wglCopyContext",
        CopyFromOtherThread = "別のスレッドの今の文脈からの wglCopyContext",
        EndedDc = "消した DC か、破棄したウィンドウの DC の画素の形式の選びと入れ替え",
        NumberedTexels = "色の番号の面の文脈で、番号からテクスチャの画像を作る使い方 (Windows は並びの崩れた、前の中身の混ざる色を入れる)",
        TexturedOutlines = "色を変えるテクスチャを貼った点・線・輪郭の多角形・滑らかな多角形を描く",
        WholeWindowDc = "GetWindowDC の DC を OpenGL の描く先にする",
        ShareWithItself = "同じ文脈どうしの wglShareLists (Windows はその場で不正なアドレスに触れて落ちる)",
    }
}
