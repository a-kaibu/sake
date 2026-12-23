//! crt の関数が止める、扱わない使い方。台帳 docs/apis.toml は列挙子の名前で照合する。

cases! {
    /// crt の、扱わない使い方。
    CrtCase, Crt {
        ArgAbove2Pow63 = "絶対値が 2^63 以上の引数",
        ConsoleStdHandleSwap = "コンソールのアプリケーションの標準の番号の差し替え",
        DaylightSavingZone = "夏時間の規則のある時間帯",
        ExceptionSpecification = "例外の指定 (throw(型)) を持つ関数",
        JmpBufWithUnwind = "後始末の関数を持つ jmp_buf (C++ の巻き戻し)",
        KindOutsideTable = "文字の種類の表の外の値",
        LeaveByNonOwner = "持っていないスレッドが抜ける",
        LocaleObject = "NULL でないロケール",
        LockOutOfRange = "範囲の外の錠の番号",
        LongjmpAcrossSeh = "SEH の枠をまたぐ longjmp",
        MbCpOemOrLocale = "_MB_CP_OEM・_MB_CP_LOCALE",
        NonCLocale = "C のロケール以外",
        NonRegularFile = "通常のファイル以外の番号",
        OpenModeCoding = "開き方の ccs (文字の符号化)",
        PoolActivationContext = "環境に渡したアクティベーション コンテキスト",
        PoolGroupNotEmpty = "物の残る組",
        PoolWaitExhausted = "対象を待つ記憶かスレッドが取れない",
        PoolWaitReserved = "NULL でない Reserved",
        PoolWithoutThreads = "0 の上限 (残っているスレッドの数で、動く数が変わる)",
        RuntimeErrorBoxNotConsole = "コンソールでないアプリケーションの実行時のエラーの窓",
        TimeAfter2038 = "2038 年 1 月 19 日より後の時刻",
        TimeBefore1970 = "1970 年より前の時刻",
        TimeNearEpochOr2038End = "1970 年の 3 日目まで と 2038 年の最後の 3 日の時刻",
        TzVariable = "環境変数 TZ の時間帯",
        UnmeasuredOverlappedStatus = "測っていない NTSTATUS の結果",
        UnmeasuredRuntimeError = "測っていない実行時のエラーの番号",
        UnwaitableRegistration = "待てない対象か、登録の間に閉じた対象",
        WildcardExpansion = "ワイルドカードを含む引数の展開 (dowildcard)",
    }
}
