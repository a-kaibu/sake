//! dnsapi の関数が止める、扱わない使い方。

sake::cases! {
    /// dnsapi の、扱わない使い方。
    DnsapiCase {
        LongName = "65536 字以上の名前",
        NonAsciiName = "同じでない、ASCII でない字を持つ名前の比べ方 (Windows は並べ方の重みで比べる)",
        UnknownFormat = "0 から 6 の他の DNS_NAME_FORMAT",
        UnreadableMessage = "NULL の番地と読めない電文",
        UnconvertibleText = "ANSI のコードページで直せない電文の文字列",
        HeapExhausted = "尽きたプロセスのヒープ",
        UnwritableReceiver = "書けないレコードと出力先",
        UnknownFreeType = "DnsFreeFlat と DnsFreeRecordList の他の返し方",
        UnknownBlock = "読めないレコードと、レコードのブロックでない番地を返すこと",
        LongList = "1024 個を超えるレコードの並び",
        TooManyStrings = "4096 個を超える TXT の文字列",
    }
}
