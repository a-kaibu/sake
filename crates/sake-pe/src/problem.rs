//! 読めない実行ファイルの、読めない理由。

/// ファイルが途中で終わっていた場所。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Part {
    /// DOS ヘッダ。
    DosHeader,
    /// PE のシグネチャと COFF ヘッダ。
    CoffHeader,
    /// オプションヘッダ。
    OptionalHeader,
    /// セクションの表。
    SectionTable,
    /// ヘッダ全体 (`SizeOfHeaders`)。
    Headers,
    /// セクションの内容。
    SectionData,
}

/// ファイルの壊れ方。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Defect {
    /// 先頭が `MZ` でない。
    DosMagic,
    /// `PE\0\0` が無い。
    PeMagic,
    /// オプションヘッダが形 (PE32・PE32+) の大きさに足りない、またはデータディレクトリの数が合わない。
    OptionalHeaderSize,
    /// アラインメントが 2 の冪でない、または範囲の外にある。
    Alignment,
    /// 基底が 64 KiB の倍数でない、またはイメージが番地の幅を越える。
    ImageBase,
    /// イメージの大きさが 0、上限より大きい、またはヘッダより小さい。
    ImageSize,
    /// セクションが揃っていない、イメージの外にある、順に並んでいない、または重なる。
    SectionLayout,
    /// 入口がイメージの外にある。
    EntryPoint,
    /// データディレクトリがイメージの外を指す。
    Directory,
    /// 再配置の表が壊れている、またはイメージの外を指す。
    Relocation,
    /// import の表が壊れている、またはイメージの外を指す。
    Import,
    /// 名前が終わらない、長すぎる、または表示できない文字を含む。
    Name,
    /// スレッドごとの記憶域 (TLS) のディレクトリが短い、または指すアドレスがイメージの外にある。
    Tls,
    /// export の表が壊れている、またはイメージの外を指す。
    Export,
    /// 読み込みの設定のディレクトリが短い、または SafeSEH の表がイメージの外にある。
    LoadConfig,
    /// x64 の関数の表 (例外のディレクトリ) がイメージの外にある。
    Exceptions,
    /// 資源のディレクトリが壊れている、三段でない、またはイメージの外を指す。
    Resource,
}

/// 正しいファイルだが、このローダが扱わないもの。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Feature {
    /// 求めた形と違う機械。値は COFF ヘッダの `Machine`。
    Machine(u16),
    /// 求めた形と違うオプションヘッダ。値は `Magic`。
    OptionalMagic(u16),
    /// DLL を最初のイメージとして読むこと。
    Dll,
    /// DLL として読むファイルが実行ファイルである。
    NotDll,
    /// ページより小さいセクションのアラインメント。
    LowAlignment,
    /// マネージドコード (COM 記述子のディレクトリ)。
    Managed,
    /// 形に無い種類の再配置。値は種類の番号。
    RelocationType(u8),
    /// ページより大きい TLS の内容のアラインメント。値はバイト数。
    TlsAlignment(u32),
}

/// 解析の失敗。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PeError {
    /// ファイルが途中で終わっている。
    Truncated(Part),
    /// ファイルが壊れている。
    Malformed(Defect),
    /// 対応範囲に無い。
    Unsupported(Feature),
}
