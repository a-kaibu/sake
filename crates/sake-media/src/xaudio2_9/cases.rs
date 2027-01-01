//! xaudio2_9 の関数が止める、扱わない使い方。

sake::cases! {
    /// xaudio2_9 の、扱わない使い方。
    Xaudio2Case {
        ConvertedEffect = "周波数の変換を受けるソース声の効果",
        PropertiesBlock = "ヒープのブロックでない XAPO の登録の情報",
        EffectFrames = "標本の数を変える効果",
        FilteredSound = "無音でない標本を、音を変えるフィルタに通す声",
        AdpcmPredictor = "表の分からない係数の番号の ADPCM のブロック",
    }
}
