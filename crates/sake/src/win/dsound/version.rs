//! DirectSoundCreate8 の装置 (版 8) と DirectSoundCreate の装置 (版 7) の違い — Windows 実機 guest/dsound8.golden。

use super::Version;

/// 版 `version` の装置が、IID_IDirectSound か `seven`、IID_IDirectSound8 か `eight` の照会に自身を返すか。
///
/// # 契約
/// - 後: IID_IDirectSound はどちらの版も、IID_IDirectSound8 は 8 の装置だけ (Windows 実機 guest/dsound.golden の qi-ds8、guest/dsound8.golden の qi-ds8-same・qi-ds-same) @test(sake::guests dsound8::the_default_host_matches_windows) @kani(dsound_device_query)
///
/// 篩型で絞らない: 版と真偽はどの値でも (比べるだけ)
#[flux_rs::spec(fn(Version, bool, bool) -> bool)]
pub(super) const fn device_answers(version: Version, seven: bool, eight: bool) -> bool {
    match version {
        Version::Seven => seven,
        Version::Eight => seven || eight,
    }
}

/// 版 `version` の装置のバッファを DuplicateSoundBuffer で写せるか。
///
/// # 契約
/// - 後: 7 の装置のバッファだけ (8 の装置のバッファの複製は Windows で測っていない) @kani(dsound_device_query)
///
/// 篩型で絞らない: 版はどの値でも (比べるだけ)
#[flux_rs::spec(fn(Version) -> bool)]
pub(super) const fn duplicable(version: Version) -> bool {
    match version {
        Version::Seven => true,
        Version::Eight => false,
    }
}

/// 版 `version` の装置の、一次バッファか `primary` のバッファが IDirectSoundBuffer8 か。
///
/// # 契約
/// - 後: 8 の装置の二次バッファだけが真 (Windows 実機 guest/dsound8.golden の second-qi-dsb8・second14-qi-dsb8。一次バッファへの照会は測っておらず照会で止める) @test(sake::guests dsound8::the_default_host_matches_windows) @kani(dsound_buffer8)
///
/// 篩型で絞らない: 版と真偽はどの値でも (比べるだけ)
#[flux_rs::spec(fn(Version, bool) -> bool)]
pub(super) const fn buffer8(version: Version, primary: bool) -> bool {
    match version {
        Version::Seven => false,
        Version::Eight => !primary,
    }
}

/// CreateSoundBuffer の DSBUFFERDESC の大きさへの答え。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum DescShape {
    /// DirectX 7 までの 0x14 バイト。
    Short,
    /// guid3DAlgorithm のある 0x24 バイト。
    WithAlgorithm,
}

/// DSBUFFERDESC の大きさへの答え。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Desc {
    /// 受ける形。
    Taken(DescShape),
    /// 出力先に触れずに E_INVALIDARG。
    Refused,
    /// Windows で測っていない。
    Unmeasured,
}

/// CreateSoundBuffer が受ける DSBUFFERDESC の大きさ `size` の形 (装置の版で違うのは断る大きさ)。
///
/// # 契約
/// - 後: 0x14 と 0x24 は `Taken` の `Short` と `WithAlgorithm` (Windows 実機 guest/dsound8.golden の primary-14・primary-24・second-14・second-24、guest/dsdesc.golden の uncoop.second、 guest/dsdesc7.golden の second.14・second.24)、7 の装置の 0x20 と 0x28 は `Refused` (guest/dsdesc7.golden の second.20・second.28)、他は `Unmeasured` @test(sake::guests dsound8::the_default_host_matches_windows) @test(sake::guests dsdesc7::the_default_host_matches_windows) @kani(dsound_desc_shape)
///
/// 篩型で絞らない: 大きさはどの値でも (比べるだけ)
#[flux_rs::spec(fn(Version, u32) -> Desc)]
pub(super) const fn desc_shape(version: Version, size: u32) -> Desc {
    match (version, size) {
        (Version::Seven | Version::Eight, 0x14) => Desc::Taken(DescShape::Short),
        (Version::Seven | Version::Eight, 0x24) => Desc::Taken(DescShape::WithAlgorithm),
        (Version::Seven, 0x20 | 0x28) => Desc::Refused,
        (Version::Seven | Version::Eight, _) => Desc::Unmeasured,
    }
}

/// DSBCAPS_PRIMARYBUFFER
pub(super) const PRIMARYBUFFER: u32 = 0x1;

/// 一次バッファの旗の組への答え。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum PrimaryFlags {
    /// 作れる。
    Made,
    /// 出力先に触れずに E_INVALIDARG。
    Refused,
    /// Windows で測っていない旗。
    Unmeasured,
}

/// 一次バッファで拒む旗: DSBCAPS_STATIC 0x2・CTRLFREQUENCY 0x20・CTRLPOSITIONNOTIFY 0x100・CTRLFX 0x200・GLOBALFOCUS 0x8000。
const PRIMARY_REFUSED: u32 = 0x8322;
/// 一次バッファで受ける旗: PRIMARYBUFFER 0x1・LOCHARDWARE 0x4・LOCSOFTWARE 0x8・CTRL3D 0x10・CTRLPAN 0x40・CTRLVOLUME 0x80・
/// STICKYFOCUS 0x4000・GETCURRENTPOSITION2 0x10000。
const PRIMARY_TAKEN: u32 = 0x1_40DD;
/// 0x24 バイトの形のときだけ受ける旗: LOCDEFER 0x40000。
const PRIMARY_WITH_ALGORITHM: u32 = 0x4_0000;

/// 一次バッファ (DSBCAPS_PRIMARYBUFFER) の旗 `flags` を形 `shape` で渡したときの答え。
///
/// # 契約
/// - 拒む: 測っていない旗があれば [`PrimaryFlags::Unmeasured`]
/// - 後: 拒む旗が一つでもあるか、0x14 バイトの形で LOCDEFER なら `Refused`、他の測った旗だけなら `Made` (Windows 実機 guest/dsdesc.golden の primary の行と guest/dsdesc7.golden の primary.*) @test(sake::guests dsdesc::the_default_host_matches_windows) @kani(dsound_primary_flags)
///
/// 篩型で絞らない: 旗はどの値でも (比べるだけ)
#[flux_rs::spec(fn(DescShape, u32) -> PrimaryFlags)]
pub(super) const fn primary_flags(shape: DescShape, flags: u32) -> PrimaryFlags {
    if flags & !(PRIMARY_REFUSED | PRIMARY_TAKEN | PRIMARY_WITH_ALGORITHM) != 0 {
        return PrimaryFlags::Unmeasured;
    }
    let deferred = match shape {
        DescShape::Short => flags & PRIMARY_WITH_ALGORITHM != 0,
        DescShape::WithAlgorithm => false,
    };
    if flags & PRIMARY_REFUSED != 0 || deferred { PrimaryFlags::Refused } else { PrimaryFlags::Made }
}

/// 旗 `flags` で作ったバッファの GetCaps の旗。
///
/// # 契約
/// - 後: DSBCAPS_LOCSOFTWARE を足す。一次バッファからは DSBCAPS_LOCHARDWARE を外す (実機 guest/dsdesc.golden) @test(sake::guests dsdesc::the_default_host_matches_windows) @kani(dsound_caps_flags)
///
/// 篩型で絞らない: 旗はどの値でも (ビットを変えるだけ)
#[flux_rs::spec(fn(u32) -> u32)]
pub(super) const fn caps_flags(flags: u32) -> u32 {
    let location = if flags & PRIMARYBUFFER != 0 { 0x4 } else { 0 };
    flags & !location | 0x8
}
