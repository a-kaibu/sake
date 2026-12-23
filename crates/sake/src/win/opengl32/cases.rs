//! opengl32 の関数が止める、扱わない使い方。台帳 docs/apis.toml は列挙子の名前で照合する。

cases! {
    /// opengl32 の、扱わない使い方。
    Opengl32Case, Opengl32 {
        ContextOfOtherSurface = "ウィンドウの DC で作った文脈をメモリ DC で、またはメモリ DC で作った文脈をウィンドウの DC で使う",
        CopyFromUnusedContext = "一度も今のものにしていない文脈からの wglCopyContext",
        CopyFromOtherThread = "別のスレッドの今の文脈からの wglCopyContext",
        EndedDc = "消した DC か、破棄したウィンドウの DC の画素の形式の選びと入れ替え",
        ShareWithItself = "同じ文脈どうしの wglShareLists (Windows はその場で不正なアドレスに触れて落ちる)",
    }
}
