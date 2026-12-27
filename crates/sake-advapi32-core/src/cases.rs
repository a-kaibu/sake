//! advapi32 の切り出した関数が止める、扱わない使い方。

sake_core::cases! {
    /// LSA の問い合わせの、扱わない使い方。
    LsaCase {
        UnknownPolicy = "開いたことの無いポリシーのハンドルの問い合わせ",
        HeapExhausted = "答えのブロックが取れないとき",
        InformationClass = "中身を測っていない区分の LsaQueryInformationPolicy",
        AccountRights = "権利の一覧を測っていない SID の LsaEnumerateAccountRights",
        LookupFlags = "0 でない旗の LsaLookupNames2",
        AccountDomain = "領域の SID を測っていないアカウントの名前引き",
        ClosedLookup = "閉じたハンドルでの名前と SID の引き",
        TooMany = "1000 を超える数の名前か SID の引き",
    }
}

sake_core::cases! {
    /// 性能カウンターの、扱わない使い方。
    PerfCase {
        UnknownProvider = "知らない (終了した) 提供側のハンドル",
        UnknownInstance = "提供側に無いインスタンスの指定",
        UnknownQuery = "知らない (閉じた) 問い合わせのハンドル",
        LongName = "32768 単位以上のインスタンスの名前",
        FarContext = "4 GiB 以上の PERF_PROVIDER_CONTEXT",
        NameCase = "ASCII でない文字の大小だけが違うインスタンスの名前",
        ForeignBlock = "プログラムが返したか壊したインスタンスの塊の解放",
        RemoteMachine = "他の機械への PerfOpenQueryHandle",
    }
}
