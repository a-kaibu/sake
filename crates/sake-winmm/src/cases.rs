//! winmm の関数が止める、扱わない使い方。

pub use sake_winmm_core::mci::MciCase;

sake::cases! {
    /// winmm の、扱わない使い方。
    WinmmCase {
        AudioEvent = "イベントでないハンドルか、知らせを使わないクライアントへの無いハンドルの IAudioClient::SetEventHandle",
        AudioExclusive = "排他モードの音の流れ",
        AudioFormat = "測っていない形の WAVEFORMATEX",
        AudioHeapFull = "音の終端の答えのブロックをヒープから取れない",
        AudioInitialize = "測っていない旗の組み合わせ・周期・長さの IAudioClient::Initialize",
        AudioInterface = "測っていない音の終端のインターフェイス",
        AudioNotObject = "音の終端のオブジェクトでないポインタ",
        AudioReleaseFlags = "測っていない旗の IAudioRenderClient::ReleaseBuffer",
        BrokenMovie = "復号できない動画",
        BrokenWaveFile = "空か、開けないか、WAVE として読めない MCI のファイル",
        ChunkIsItsParent = "親と同じ MMCKINFO へ降りる",
        EmptyWaveDevice = "ファイルの無い WAVE の装置への測っていない命令",
        MmioChangedByProcedure = "手続きの中から同じ HMMIO を使う",
        MmioHandlesExhausted = "HMMIO の値を使い切る",
        MmioNameTooLong = "完全な名前が MAX_PATH を超える mmioOpen",
        MovieWithoutWindow = "映すウィンドウを決めない動画の再生",
        NonAsciiFourcc = "ASCII でない塊の名前",
        OtherMmioFlags = "測っていない mmio の旗",
        OtherMmioOpen = "測っていない mmioOpen の指定",
        ResolutionOverflow = "同じ分解能を 2^32 回要求する",
        ScaledMovie = "動画と違う大きさに映す",
        SecondMovie = "二つ目の動画の装置",
        SecondMovieWindow = "映すウィンドウの二度目の指定",
        ThreeOrMoreChannels = "3 チャンネル以上",
        UnmeasuredMciDevice = "開いていない装置の番号への測っていない命令",
        UnopenableMovie = "開けないか空の動画のファイル",
        UnopenedMmio = "開いていない HMMIO",
        UnreadableAudioArgument = "読めない音の終端の引数",
        UnreadableChunkInfo = "読めない MMCKINFO",
        UnreadableMmioData = "読めない書く元",
        UnreadableMmioInfo = "読めない MMIOINFO",
        UnreadableWaveFormat = "読めない WAVEFORMATEX",
        UnwritableAudioOut = "書けない音の終端の出力先",
        UnwritableBuffer = "書けない入れ物",
        UnwritableChunkInfo = "書けない MMCKINFO",
        UnwritableMciStruct = "書けない MCI の命令の構造体",
        UnwritableMmioInfo = "書けない MMIOINFO",
        UnwritableWaveOutOut = "書けない HWAVEOUT の出力先",
        WideMovieCommand = "W 版か、測っていない旗の動画の装置の命令",
    }
}
