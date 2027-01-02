//! windowscodecs の関数が止める、扱わない使い方。

sake_core::cases! {
    /// windowscodecs の、扱わない使い方。
    WindowscodecsCase {
        NotWicObject = "このインターフェイスの WIC の物でないポインタ",
        ForeignSource = "ゲストが自分で作った IWICBitmapSource",
        ForeignInterface = "ゲストが自分で作った源が、IWICBitmapSource のほかに答えるインターフェイス",
        UnmeasuredInterface = "答えるか測っていない IID",
        UnmeasuredFormat = "WIC が知っているが、画素の並びを測っていない形式",
        FloatScaler = "答えが単精度の小数の形式になる大きさの変換 (16 ビットの灰色と 64 ビットの色の Fant)",
        HugeScaler = "一辺が 2^24 画素を超える大きさの変換",
        ForeignStream = "ゲストが自分で作った IStream",
        UnmeasuredSniff = "名乗りの大きさを測っていない使い方の後で、ゲストの流れから作るデコーダー",
        AcceptedInterface = "ゲストの流れが知らないインターフェイスに答えた (Windows は落ちる)",
        BrokenScaler = "ゲストの作った源が行の途中で断った大きさの変換の、次の写し",
        AdriftStream = "絵の読み手が読み終えた所からの、今の位置を使う方法 (どこまで読むかを測っていない)",
        ChangedFile = "デコーダーを作った後で中身か位置の変わった流れ",
        UnmeasuredFile = "Windows の読み方を測っていない作りの絵のファイルと、読んでいない入れ物 (TIFF・ICO など)",
        ReadCount = "読み足したか分からない写しの後の、0 でなかった最後のエラー",
        UnwritableOut = "ファイルを読み終えた後で書けないと分かった出力先",
        Metadata = "Windows の答えを測っていないメタデータの塊と名前",
        EmptyFrame = "GIF の途中の絵を飛ばして終わりより後の番目を求める GetFrame (Windows は中身の無い絵を返す)",
        SkippedPast = "メタデータの名前の並びの終わりを越える Skip (Windows は落ちる)",
        EmbeddedJpeg = "流れの途中から始まる JPEG の、上の行へ戻る写し",
        ColorProfile = "色のプロファイルを持つ絵の GetColorContexts",
        FileAccess = "読むだけでも書くだけでもないアクセスで開くファイル",
        FileNotWritten = "書けないファイル",
        UnopenableFile = "空のファイルと、無い・共有できないの他の理由で読めないファイル",
        StreamSetTwice = "ファイルを読んでいる間に、別のスレッドが初期化した IWICStream",
        UnmeasuredEncoder = "BMP・PNG・JPEG のエンコーダーの、まだ扱わない使い方",
        UnmeasuredOption = "エンコーダーの絵の設定の、まだ扱わない値",
        CutStream = "流れの一部に入りきらない書き込み",
        EncoderSource = "WriteSource の、答えを測っていない画素の形式",
        EncoderArgument = "エンコーダーの、答えを測っていない引数",
        UnmeasuredComponent = "画素の形式でない、登録された部品の情報",
        UnmeasuredName = "印字できる ASCII でない字のある短い名前 (Windows は言葉として比べる)",
    }
}
