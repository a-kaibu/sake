//! 切り出した OpenGL の関数が止める、扱わない使い方。

sake_core::cases! {
    /// OpenGL の、扱わない使い方。
    GlCase {
        WeavePastTable = "形の表の後の語の glInterleavedArrays (Windows は表の後のメモリを形として読み、決まらない配列を覚える)",
        OutsideBuffer = "バッファの中身の外か、写しているバッファの要素で描く (仕様で答えが決まらない)",
        OutsideRange = "番号が範囲の外の glDrawRangeElementsWIN (Windows は呼び出しの中で不正なアドレスに触れて落ちる)",
        LastList = "名前 0xffffffff のリストがあるときに、その名前まで消す glDeleteLists (Windows はその場で不正なアドレスに触れて落ちる)",
    }
}
