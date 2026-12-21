//! dsound の関数が止める、扱わない使い方。台帳 docs/apis.toml は列挙子の名前で照合する。

cases! {
    /// dsound の、扱わない使い方。
    DsoundCase, Dsound {
        BufferDescNot0x14 = "0x14 でも 0x24 でもない DSBUFFERDESC の大きさ",
        CapsTooSmall = "DSCAPS より小さい大きさ",
        CooperativeLevelNotDevice = "装置でないオブジェクトの協調レベル",
        Ctrl3dAlgorithm = "DSBCAPS_CTRL3D と 3D の算法の GUID を併せた DSBUFFERDESC",
        DuplicateNonBuffer = "バッファでないオブジェクトの複写",
        DuplicateVersion8 = "IDirectSound8 の装置のバッファの複製",
        LockPrimaryBuffer = "一次バッファの Lock",
        NonPcmFormat = "PCM でない形式",
        NonzeroPlayReserved = "Play の reserved が 0 でない",
        NotDevice = "装置でないオブジェクトでのバッファ作成",
        NotDirectSoundObject = "DirectSound のオブジェクトでないポインタ",
        NotNotify = "Notify でないオブジェクト",
        NotSoundBuffer = "バッファでない DirectSound のオブジェクト",
        NotifyFacadeBody = "Notify でない facade の本体",
        NotifyTargetNotBuffer = "バッファでない通知対象",
        NullCertificationOut = "VerifyCertification の出力先 NULL",
        OtherDeviceGuid = "系の既定の装置を指す GUID (DSDEVID_DefaultPlayback など)",
        OtherPlayFlags = "DSBPLAY_LOOPING 以外のフラグ",
        PrimaryBuffer8Query = "IDirectSound8 の一次バッファへの IDirectSoundBuffer8 の照会",
        PrimaryBufferFlags = "測っていない一次バッファの旗",
        SoundBufferTooLarge = "大きすぎる音のバッファ",
        TooManyNotifications = "大きすぎる通知の列",
        UnmeasuredFacadeQuery = "IUnknown の facade への IDirectSound8・IDirectSoundBuffer8 の照会",
        UnplayablePcmOrUnaligned = "出力できない PCM 形式またはフレームに揃わない長さ",
        UnreadableArgs = "読めない引数",
        UnwritableOut = "書けない出力先",
    }
}
