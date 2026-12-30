//! opengl32 の関数が止める、扱わない使い方。

sake::cases! {
    /// opengl32 の、扱わない使い方。
    Opengl32Case {
        BrokenQuadric = "gluNewQuadric の返したままでない (番号を書き換えたか消した後の) GLUquadric を使う",
        ContextOfOtherSurface = "ウィンドウの DC で作った文脈をメモリ DC で、またはメモリ DC で作った文脈をウィンドウの DC で使う",
        CopyFromUnusedContext = "一度も今のものにしていない文脈からの wglCopyContext",
        CopyFromOtherThread = "別のスレッドの今の文脈からの wglCopyContext",
        EndedDc = "消した DC か、破棄したウィンドウの DC の画素の形式の選びと入れ替え",
        UnsetNormals = "法線を面ごと (GLU_FLAT) にした球と円柱の、塗り以外の描き方 (Windows の glu32 は値を入れていないメモリを法線にする)",
        WholeWindowDc = "GetWindowDC の DC を OpenGL の描く先にする",
        ProgramDraw = "glUseProgram で選んだプログラムで描く",
        UnreadShader = "読める書き方の外の GLSL の glCompileShader",
        ShareWithItself = "同じ文脈どうしの wglShareLists (Windows はその場で不正なアドレスに触れて落ちる)",
    }
}
