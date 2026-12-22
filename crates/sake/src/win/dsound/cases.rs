//! dsound の関数が止める、扱わない使い方。台帳 docs/apis.toml は列挙子の名前で照合する。

cases! {
    /// dsound の、扱わない使い方。
    DsoundCase, Dsound {
        BufferDescSize = "0x14 でも 0x24 でもない DSBUFFERDESC の大きさ",
        CapsTooSmall = "DSCAPS より小さい大きさ",
        DuplicateNonBuffer = "バッファでないオブジェクトの複写",
        DuplicateVersion8 = "IDirectSound8 の装置のバッファの複製",
        LockPrimaryBuffer = "協調レベル 4 (DSSCL_WRITEPRIMARY) の装置の一次バッファの Lock",
        NonPcmFormat = "PCM でない形式",
        NonzeroPlayReserved = "Play の reserved が 0 でない",
        NotDevice = "装置でないオブジェクト",
        NotDirectSoundObject = "DirectSound のオブジェクトでないポインタ",
        NotNotify = "Notify でないオブジェクト",
        NotSoundBuffer = "バッファでない DirectSound のオブジェクト",
        NotifyFacadeBody = "Notify でない facade の本体",
        NotifyTargetNotBuffer = "バッファでない通知対象",
        NullCertificationOut = "VerifyCertification の出力先 NULL",
        OtherDeviceGuid = "系の既定の装置を指す GUID (DSDEVID_DefaultPlayback など)",
        OtherLockFlags = "測っていない Lock の旗 (再生中のバッファの旗、二つ以上の旗)",
        OtherPlayFlags = "DSBPLAY_LOOPING 以外のフラグ",
        PrimaryAtWriteLevel = "協調レベル 4 (DSSCL_WRITEPRIMARY) の装置の一次バッファの SetFormat",
        PrimaryBuffer8Query = "IDirectSound8 の一次バッファへの IDirectSoundBuffer8 の照会",
        PrimaryBufferFlags = "DSBCAPS_CTRLVOLUME・DSBCAPS_STICKYFOCUS・DSBCAPS_GLOBALFOCUS のどれか一つの他を足した一次バッファの旗",
        PrimaryOutlivesDevice = "手放した装置の一次バッファの SetFormat と Lock",
        SoundBufferTooLarge = "大きすぎる音のバッファ",
        TooManyNotifications = "大きすぎる通知の列",
        UnmeasuredAlgorithm = "Windows で測っていない 3D の算法の GUID",
        UnmeasuredFacadeQuery = "IUnknown の facade への IDirectSound8・IDirectSoundBuffer8 の照会",
        UnplayablePcmOrUnaligned = "出力できない PCM 形式またはフレームに揃わない長さ",
        UnreadableArgs = "読めない引数",
        UnwritableOut = "書けない出力先",
    }
}
