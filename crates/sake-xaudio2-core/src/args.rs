//! XAudio2 の呼び出しの引数の型。意味の違う語を取り違えるとコンパイルが通らない。

sake_winapi::word_args! {
    u32, core::convert::identity;
    /// IXAudio2 のポインタ。
    EngineRef,
    /// IXAudio2Voice のポインタ。
    VoiceRef,
    /// IXAudio2EngineCallback のポインタ。
    ListenerRef,
    /// IXAudio2VoiceCallback のポインタ。
    VoiceCallbackRef,
    /// OperationSet の番号。
    OperationArg,
    /// 出力装置の番号。
    DeviceIndex,
    /// XAudio2Create の旗。
    CreateFlags,
    /// 使うプロセッサの指定 (XAUDIO2_PROCESSOR)。
    Processor,
    /// XAudio2CreateWithVersionInfo の NTDDI の版。
    NtdiVersion,
    /// 声を作る旗。
    VoiceFlags,
    /// Start と Stop の旗。
    PlayFlags,
    /// GetState の旗。
    StateFlags,
    /// チャンネルの数。
    ChannelCount,
    /// 一秒のサンプルの数。
    SampleRate,
    /// ProcessingStage。
    ProcessingStage,
    /// AUDIO_STREAM_CATEGORY。
    StreamCategory,
    /// エフェクトの並びの中の番号。
    EffectIndex,
    /// エフェクトの設定のバイト数。
    ByteCount,
}

sake_winapi::portable_low!(VoiceRef, ChannelCount, StateFlags, PlayFlags, OperationArg, SampleRate, EffectIndex, ByteCount, EngineRef, ListenerRef, CreateFlags, Processor, DeviceIndex, NtdiVersion, VoiceCallbackRef, VoiceFlags, ProcessingStage, StreamCategory);
