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

sake_core::cases! {
    /// advapi32 の、扱わない使い方。
    Advapi32Case {
        UnmeasuredInheritance = "受け継ぐ中身を測っていないフォルダーと DACL",
        OtherSecuredObject = "ファイルとフォルダーの他の種類の対象の記述子",
        OtherSecurityPart = "測っていない記述子の部分 (ラベルと SACL)",
        InvalidSecuritySid = "SID でない所有者と組",
        AceWithData = "SID の後に 0 でない条件か属性のある項目",
        AclRevisionOver255 = "255 を超える一覧の版",
        CryptFlags = "暗号のサービスの関数の 0 でない旗",
        ForeignCryptHandle = "開いていない暗号のサービスのハンドル",
        HeapExhausted = "尽きたプロセスのヒープ",
        NotAllocatedSid = "AllocateAndInitializeSid が作っていない SID",
        OtherSystem = "別の機械の特権の名前",
        OtherPrivilegeAdjustment = "特権の有効と無効のほかの変え方 (全て無効・前の状態・ほかの属性) か、持つかを測っていない特権",
        NotToken = "トークンでない開いたハンドル",
        UnmeasuredPolicyAccess = "答えを測っていない権利の組の LsaOpenPolicy",
        UnmeasuredStatus = "写す先を測っていない NTSTATUS",
        ForeignMemory = "LsaFreeMemory に渡したヒープのブロックでない番地",
        PolicyWrite = "管理者に上げたプロセスの LsaAddAccountRights (方針の書き換え)",
        UnmeasuredAccess = "判定を測っていない一覧・項目・SID・所有者",
        UnwritableAccessStatus = "書けない成否の受け取り先を渡した AccessCheck",
        ElevatedSystemSecurity = "管理者に上げたプロセスの ACCESS_SYSTEM_SECURITY の判定",
        ShortUndefinedAccess = "定義の無い権利と足りない特権の組の大きさを合わせた AccessCheck",
        PseudoTokenAccess = "疑似ハンドルのトークンの AccessCheck",
        LowImpersonation = "匿名と識別の水準の ImpersonateSelf (その間はすべての物を開く呼び出しが拒まれる)",
        ChildThreadToken = "子のプロセスのスレッドのトークン",
        TokenAttributes = "セキュリティ記述子を渡した DuplicateTokenEx",
        OtherCryptProvider = "答えを測った名前・種類・旗の組でない提供者",
        OtherHashAlgorithm = "測っていないハッシュの番号と鍵つきのハッシュ",
        ProviderKey = "提供者の種類とハッシュと鍵の、測っていない組の鍵の操作",
        OtherHashParam = "HP_ALGID・HP_HASHVAL・HP_HASHSIZE でないハッシュの項目",
        OtherKeyAlgorithm = "RC4 と AES でない鍵のアルゴリズムと測っていない鍵の旗",
        OtherAesUse = "測っていない長さや組の、AES の鍵の暗号化と復号",
        OtherKeySetting = "測っていない鍵の項目の値を変える CryptSetKeyParam",
        OtherKeyParam = "測っていない鍵の項目",
        HighAddress = "4 GiB より先を指す構造体の中の番地",
        DescriptorAddress = "4 GiB より先を指すセキュリティ記述子の番地",
        CryptNullArgument = "CryptEncrypt・CryptDecrypt の測っていない NULL の引数",
        OtherPublicKey = "測っていない RSA の公開鍵の並び・旗・項目",
        WrappedKey = "鍵で包んだ鍵の並びと書き出し",
        SignatureDescription = "説明のある署名の確かめと署名",
        KeyGeneration = "測っていない鍵の生成の番号と旗",
        OtherProcessToken = "自分の疑似ハンドルと NULL の他のプロセスのトークン",
        OtherToken = "NULL でない (今のスレッドのものでない) トークン",
        ZeroSizedAce = "大きさ 0 の項目のある並び (Windows は戻らない)",
        SidTextOver512 = "512 文字を超える SID の文字",
        CredentialTextOver32k = "32767 文字 (A 版はバイト) を超える資格情報の名前",
        CredentialBlobOver16m = "16 MiB を超える資格情報のバイトの並び",
        FreedNotBlock = "読めるがヒープのブロックの先頭でない番地の CredFree",
        SizelessOut = "大きさの無い受け取り先",
        SddlForm = "実機で測っていない形の SDDL の文字列",
        UnmeasuredMembership = "所属を測っていない SID (組み込みの Administrators・Users・Power Users の他)",
        UnmeasuredTokenInformation = "種類・水準・昇格の種類・昇格したか・整合性の水準の他の種類の問い",
        UnreadableArgs = "読めない引数",
        UnreadableName = "読めない名前",
        UnwritableRandom = "書けない乱数の受け取り先",
        UnwritableReceiver = "書けない受け取り先",
    }
}

sake_core::cases! {
    /// イベントログの、扱わない使い方。
    EventLogCase {
        RemoteServer = "他の機械への RegisterEventSource (サーバーの名前が空でない)",
        HandlesExhausted = "渡すハンドルが尽きた",
        UnreadableText = "読めない文字列か文字列の配列",
        UserSid = "利用者の SID を付けた ReportEvent",
        LongBeyondAscii = "大きさの上限の近くの、ASCII の外の字のある A の文字列の ReportEvent",
    }
}

sake_core::cases! {
    /// ETW の提供者の、扱わない使い方。
    EtwCase {
        HandlesExhausted = "渡す登録のハンドルか活動の番号が尽きた",
        UnwritableReceiver = "書けない登録のハンドルか活動の番号の受け取り先",
        InformationClass = "中身を測っていない区分と情報の EventSetInformation",
        Traits = "中身を測っていない提供者の特性 (名前の後の項目、登録の後の壊れた特性)",
        UnreadableTraits = "読めない提供者の特性",
        NullDescriptor = "記述子が NULL の EventWriteTransfer と EventWriteEx",
        NullActivityCode = "知らない操作で番号が NULL の EventActivityIdControl",
        UnreadableActivity = "読めない活動の番号",
    }
}

sake_core::cases! {
    /// サービス制御マネージャーの、扱わない使い方。
    ServiceCase {
        RemoteMachine = "他の機械の OpenSCManager (機械の名前が空でない)",
        Builtin = "Windows に初めから入っているサービスの OpenService",
        DatabaseAndAccess = "開けないデータベースと与えられないアクセスを合わせた OpenSCManager",
        PrivilegeAndDenied = "ACCESS_SYSTEM_SECURITY と与えられないアクセスを合わせた OpenSCManager",
        UnreadableText = "読めない名前か、ASCII の外の字のある 256 バイトを超える A の名前",
        UnmeasuredCreate = "名前が空か実行ファイルのパスが NULL の CreateService",
        UnmeasuredReceiver = "受け取り先が NULL のサービスの状態の関数",
        UnmeasuredHandler = "名前か関数が NULL の RegisterServiceCtrlHandler",
        UnmeasuredTable = "表が NULL か空の StartServiceCtrlDispatcher",
        StatusHandle = "サービスでないプロセスの、0 でないハンドルの SetServiceStatus",
        ManagerDescriptor = "記述子を読めるマネージャーの QueryServiceObjectSecurity か、読めない記述子の SetServiceObjectSecurity",
        HandlesExhausted = "渡すハンドルが尽きた",
    }
}
