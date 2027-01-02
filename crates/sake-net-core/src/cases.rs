//! ws2_32 の関数が止める、扱わない使い方。

sake_core::cases! {
    /// ws2_32 の、扱わない使い方。
    Ws2_32Case {
        HeapExhausted = "inet_ntoa や名前の表の答えの入れ物を取れないヒープ",
        LongDatabaseAnswer = "4096 バイトを超える gethostbyname の答え",
        LongAddressText = "4096 バイトを超える住所の文字列",
        NullWsaData = "NULL の WSADATA",
        ResolveBadPointer = "名前を引く関数の読めないか書けない引数",
        ResolveCompatibleName = "先頭の 96 ビットが 0 の IPv6 の番地の正しい名前",
        ResolveHints = "測っていない旗の getaddrinfo",
        ResolveLongName = "1025 バイトを超える名前の getaddrinfo",
        ResolveOwnName = "この機械の名前か、よその機械とも数とも分からない名前の getaddrinfo",
        ReverseLookup = "外との通信を引き受けた実行の、機械の外の番地の gethostbyaddr",
        WideSocketNumber = "4 GiB を超える番号を持つ fd_set",
        SocketBadPointer = "ソケットの関数の読めないか書けない引数",
        SocketHandleClosed = "CloseHandle で閉じたか下位のビットを立てて閉じたソケットの番号",
        SocketLowBits = "下位の 2 ビットを立てたソケットの番号",
        SocketsExhausted = "ソケットの通し番号かハンドルの表の終わり",
        UnmeasuredInet6Name = "測っていない AF_INET6 の番地",
        UnmeasuredSocketArgs = "測っていない組合せのソケットの家族・種類・手順",
        UnmeasuredSocketCommand = "測っていない ioctlsocket と WSAIoctl の命令",
        ExtensionFunction = "AcceptEx などの拡張の関数の番地",
        OverlappedTransfer = "重ねた入出力の WSASend と WSARecv",
        TooManyBuffers = "1024 を超える WSABUF",
        UnmeasuredTransferFlags = "測っていない send と recv の旗",
        SendTooLarge = "16 MiB を超える一度の send",
        ProtocolInfo = "目録の番号を持つ WSAPROTOCOL_INFO の WSASocket",
        LargeSocketSet = "4096 を超える fd_set",
        NegativeTimeout = "負の百万分の一秒の select の期限",
        UnmeasuredSocketOption = "測っていないソケットの設定",
        TextBufferFreed = "ゲストが書けなくした inet_ntoa や名前の表の入れ物",
        UnmeasuredWinsockVersion = "Windows で測っていない版 (0.x・1.1・2.0・2.2・3.3 の他)",
        UnreadableAddressText = "読めない住所の文字列",
        UnwritableWsaData = "書けない WSADATA",
    }
}
