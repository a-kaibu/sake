//! 切り出した OpenGL の関数が止める、扱わない使い方。

sake_core::cases! {
    /// OpenGL の、扱わない使い方。
    GlCase {
        WeavePastTable = "形の表の後の語の glInterleavedArrays (Windows は表の後のメモリを形として読み、決まらない配列を覚える)",
        OutsideBuffer = "バッファの中身の外か、写しているバッファの要素で描く (仕様で答えが決まらない)",
        WideNegativeElement = "x64 のプログラムが負の番号の要素を配列から読む (Windows は手前でない番地に触れて落ちる)",
        OutsideRange = "番号が範囲の外の glDrawRangeElementsWIN (Windows は呼び出しの中で不正なアドレスに触れて落ちる)",
        NumberedTexels = "色の番号の面の文脈で、番号からテクスチャの画像を作る使い方 (Windows は並びの崩れた、前の中身の混ざる色を入れる)",
        IndexPastTable = "色の表の外の番号のある番号のテクスチャを、色で読む glGetTexImage (Windows は表の後のメモリを読む)",
        TableOutside = "始まりが負か、始まりと数の和が 31 ビットを超える glColorSubTableEXT (Windows は表の外のメモリに書く)",
        TableTooWide = "色の数が 2 の 24 乗を超える glColorTableEXT",
        EndedDc = "消した DC か、破棄したウィンドウの DC の画素の形式の選びと入れ替え",
        WholeWindowDc = "GetWindowDC の DC を OpenGL の描く先にする",
        UndrawnFormat = "ドライバーの複数の標本か 8 ビットより深い色の画素の形式を描く先に選ぶ",
        ContextOfOtherSurface = "ウィンドウの DC で作った文脈をメモリ DC で、またはメモリ DC で作った文脈をウィンドウの DC で使う",
        CopyFromUnusedContext = "一度も今のものにしていない文脈からの wglCopyContext",
        CopyFromOtherThread = "別のスレッドの今の文脈からの wglCopyContext",
        ShareWithItself = "同じ文脈どうしの wglShareLists (Windows はその場で不正なアドレスに触れて落ちる)",
        ProgramDraw = "glUseProgram で選んだプログラムで描く",
        BrokenQuadric = "gluNewQuadric の返したままでない (番号を書き換えたか消した後の) GLUquadric を使う",
        UnsetNormals = "法線を面ごと (GLU_FLAT) にした球と円柱の、塗り以外の描き方 (Windows の glu32 は値を入れていないメモリを法線にする)",
        DriverSelection = "ドライバーの文脈の選択とフィードバックの描き方 (1.1 と、当たりの奥行きの値や受け付ける呼び出しが違う)",
        LostNameDepth = "バッファの無い選択を断られた後の GL_NAME_STACK_DEPTH (Windows は値を入れていないメモリを答える)",
        SelectedImage = "選択かフィードバックの間の glAccum と glBlitFramebuffer",
        SelectedProgram = "選択かフィードバックの間にプログラムで描く",
        UnsetFeedbackCoords = "テクスチャを切ったままの座標を書くフィードバックで、切り取りが作る頂点 (Windows は値を入れていないメモリを書く)",
        IndexedFeedback = "色の番号の形式の、色を書くフィードバック",
        UnreadShader = "読める書き方の外の GLSL の glCompileShader",
        UnsettledActive = "有効な一様変数と属性を sake が決めきれないプログラム (同じ式同士の差や、定数の重みの mix など) の問い合わせ",
        AssemblyProgramQuery = "ARB の組み立て言語のプログラムの、長さのほかの glGetProgramivARB の問い合わせ",
        UnmeasuredMipmap = "縮め方を測っていない画像 (縁のある画像と、8 ビットの RGB・RGBA・明るさ・アルファ・強さの他の内部の形式) の glGenerateMipmap",
        LastList = "名前 0xffffffff のリストがあるときに、その名前まで消す glDeleteLists (Windows はその場で不正なアドレスに触れて落ちる)",
    }
}
