//! xaudio2_9 の関数が止める、扱わない使い方。

sake::cases! {
    /// xaudio2_9 の、扱わない使い方。
    Xaudio2Case {
        DefaultMatrix = "既定の行列を Windows で測っていない送り方 (9 チャンネル以上か、既定でない話者の配置)",
        EffectChain = "32 個を超える効果の列",
        EffectChannels = "チャンネルの数を変える効果",
        MeterFormat = "音量メーターに尋ねる、Windows で測っていない形式",
        MeterUnlocked = "lock していない音量メーターの値 (実機は落ちる)",
        MeterChannels = "lock したより多いチャンネルの音量メーターの値 (実機は初期化していないメモリを返す)",
        ConvertedEffect = "周波数の変換を受けるソース声の効果",
        LegacyEffect = "2.7 の効果",
        EffectAnswer = "Windows で順を測っていない効果の答え方",
        PropertiesBlock = "ヒープのブロックでない XAPO の登録の情報",
        EffectFrames = "標本の数を変える効果",
        EffectEngineRelease = "効果の列を持つ声を残したエンジンの片付け",
        FilteredSound = "無音でない標本を、音を変えるフィルタに通す声",
        IdleStopListener = "XAUDIO2_STOP_ENGINE_WHEN_IDLE で作ったエンジンの知らせの受け手",
        LastReleaseInCallback = "知らせの中での最後の Release",
        NamedDevice = "Windows で測っていない、番号の文字列で選ぶ出力の終端",
        NotEngine = "IXAudio2 でないポインタ",
        NotVoice = "このエンジンの声でないポインタ",
        SubmixFlag = "混ぜる声の、説明の無い旗 0x400",
        AdpcmPredictor = "表の分からない係数の番号の ADPCM のブロック",
        WmaSource = "WMA の形式のソース声",
        Uninitialized = "Initialize の前の 2.7 のエンジンの、装置を調べる他の方法",
        InitializedTwice = "2.7 のエンジンの二度目の Initialize (実機は落ちる)",
        SourceWithoutMaster = "主の声の無い 2.7 のエンジンのソース声 (実機は落ちる)",
        SecondMaster = "2.7 のエンジンの二つ目の主の声 (実機は受ける)",
        LegacyMasterFlags = "2.7 の主の声の 0 でない旗 (実機は受ける)",
        LegacyFormat = "2.9 が断る形式の 2.7 のソース声 (nBlockAlign が合わなくても実機は受ける)",
    }
}
