//! imagehlp の関数が止める、扱わない使い方。

sake_core::cases! {
    /// imagehlp の、扱わない使い方。
    ImagehlpCase {
        OtherProcessSymbols = "現在のプロセスの疑似ハンドルでないハンドルのシンボルの処理",
        BuiltinImage = "互換層の DLL の番地の SymGetModuleBase64",
        CoffSymbols = "COFF のシンボルの表を持つ像のシンボルの問い",
        SymbolFile = "PDB のある像のシンボルの問い",
        UnmappedDebugData = "像に写されていないデバッグの記録",
        UnnamedExports = "名前の無い export を持つ像のシンボルの問い",
        LongExportName = "4096 バイト以上の export の名前と PDB のパス",
        DecoratedExport = "飾られた名前を戻す指定の下の、飾られた export の名前",
        EmptyNameBuffer = "名前を受ける長さが 0 の SymFromAddr",
        LongSearchPath = "4096 バイト以上のシンボルを探す道",
        NoRoomForRecord = "関数の記録の置き場が取れない SymFunctionTableAccess64",
        HeaderCutShort = "検査和の欄の前で終わる像 (Windows は像の後ろを読んで落ちる)",
        OddHeaderAndLength = "奇数の番地の見出しと奇数の長さの像",
        PrefixOutOfPath = "道筋の外で終わる区切り",
        PathOutsideCodePage = "ANSI のコードページに無い文字を持つ、見つけた道筋",
        ConcurrentCertificateFile = "読み書き中のファイルの証明書の関数",
        OverlappedCertificateFile = "FILE_FLAG_OVERLAPPED で開いたファイルの証明書の関数",
        HugeCertificateFile = "4 GiB を超えるファイルか 16 MiB を超える証明書",
        CertificateIoFailed = "証明書の関数のファイルの読み書きの失敗や、読む途中で変わったファイル",
        CertificateType = "5 から 0xFD の証明書の型の数え方",
        TableBeyondFile = "ファイルより長い証明書の表に項目を足す",
        MappedCertificateShrink = "写像の残るファイルを短くする ImageRemoveCertificate",
        DigestWraps = "節の中身の位置が 32 ビットを回り込む像の ImageGetDigestStream",
        DigestOverlapped = "節の表がオプションの見出しに重なる像の ImageGetDigestStream",
        DigestHeapExhausted = "署名の対象を置くヒープが無い",
        LongDecoratedName = "65536 字より長い修飾名",
        TypeOnlyName = "UNDNAME_NO_ARGUMENTS (0x2000) を型の符号化でない名前に指定",
    }
}
