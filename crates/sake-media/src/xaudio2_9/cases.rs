//! xaudio2_9 の関数が止める、扱わない使い方。

sake::cases! {
    /// xaudio2_9 の、扱わない使い方。
    Xaudio2Case {
        DefaultMatrix = "既定の行列を Windows で測っていない送り方 (9 チャンネル以上か、既定でない話者の配置)",
        EffectChain = "効果 (XAPO) の列を付けた声",
        FilteredSound = "無音でない標本を、音を変えるフィルタに通す声",
        IdleStopListener = "XAUDIO2_STOP_ENGINE_WHEN_IDLE で作ったエンジンの知らせの受け手",
        LastReleaseInCallback = "知らせの中での最後の Release",
        NamedDevice = "Windows で測っていない、番号の文字列で選ぶ出力の終端",
        NotEngine = "IXAudio2 でないポインタ",
        NotVoice = "このエンジンの声でないポインタ",
        SubmixFlag = "混ぜる声の、説明の無い旗 0x400",
        AdpcmPredictor = "表の分からない係数の番号の ADPCM のブロック",
        WmaSource = "WMA の形式のソース声",
    }
}
