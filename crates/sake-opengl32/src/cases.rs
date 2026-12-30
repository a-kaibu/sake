//! opengl32 の関数が止める、扱わない使い方。

sake::cases! {
    /// opengl32 の、扱わない使い方。
    Opengl32Case {
        BrokenQuadric = "gluNewQuadric の返したままでない (番号を書き換えたか消した後の) GLUquadric を使う",
        UnsetNormals = "法線を面ごと (GLU_FLAT) にした球と円柱の、塗り以外の描き方 (Windows の glu32 は値を入れていないメモリを法線にする)",
        ProgramDraw = "glUseProgram で選んだプログラムで描く",
        UnreadShader = "読める書き方の外の GLSL の glCompileShader",
    }
}
