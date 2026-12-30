//! 切り出した OpenGL の関数が止める、扱わない使い方。

sake_core::cases! {
    /// OpenGL の、扱わない使い方。
    GlCase {
        WeavePastTable = "形の表の後の語の glInterleavedArrays (Windows は表の後のメモリを形として読み、決まらない配列を覚える)",
        OutsideBuffer = "バッファの中身の外か、写しているバッファの要素で描く (仕様で答えが決まらない)",
        OutsideRange = "番号が範囲の外の glDrawRangeElementsWIN (Windows は呼び出しの中で不正なアドレスに触れて落ちる)",
        NumberedTexels = "色の番号の面の文脈で、番号からテクスチャの画像を作る使い方 (Windows は並びの崩れた、前の中身の混ざる色を入れる)",
        IndexPastTable = "色の表の外の番号のある番号のテクスチャを、色で読む glGetTexImage (Windows は表の後のメモリを読む)",
        TableOutside = "始まりが負か、始まりと数の和が 31 ビットを超える glColorSubTableEXT (Windows は表の外のメモリに書く)",
        TableTooWide = "色の数が 2 の 24 乗を超える glColorTableEXT",
        LastList = "名前 0xffffffff のリストがあるときに、その名前まで消す glDeleteLists (Windows はその場で不正なアドレスに触れて落ちる)",
    }
}
