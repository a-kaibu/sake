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
