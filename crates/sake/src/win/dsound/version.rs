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
/// - 後: 0x14 と 0x24 は `Taken` の `Short` と `WithAlgorithm` (Windows 実機 guest/dsound8.golden の primary-14・primary-24・second-14・second-24、guest/dsdesc.golden の uncoop.second、 guest/dsdesc7.golden の second.14・second.24、guest/dsoundseven.golden の second.short・second.zero)、7 の装置の 0x20 と 0x28 は `Refused` (guest/dsdesc7.golden の second.20・second.28)、他は `Unmeasured` @test(sake::guests dsound8::the_default_host_matches_windows) @test(sake::guests dsdesc7::the_default_host_matches_windows) @test(sake::guests dsoundseven::the_default_host_matches_windows) @kani(dsound_desc_shape)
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

/// guid3DAlgorithm の中身。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Algorithm {
    /// 既定 (全て 0 の GUID、または算法の欄の無い形)。
    Default,
    /// DS3DALG_NO_VIRTUALIZATION。
    NoVirtualization,
    /// DS3DALG_HRTF_FULL か DS3DALG_HRTF_LIGHT。
    Hrtf,
    /// 知られていない GUID (欄を書かずに渡したごみの値)。
    Unknown,
}

/// DS3DALG_NO_VIRTUALIZATION {C241333F-1C1B-11D2-94F5-00C04FC28ACA}・DS3DALG_HRTF_FULL {C2413340-…}・DS3DALG_HRTF_LIGHT {C2413342-…}。
const NO_VIRTUALIZATION: [u8; 16] = [0x3F, 0x33, 0x41, 0xC2, 0x1B, 0x1C, 0xD2, 0x11, 0x94, 0xF5, 0x00, 0xC0, 0x4F, 0xC2, 0x8A, 0xCA];
const HRTF_FULL: [u8; 16] = [0x40, 0x33, 0x41, 0xC2, 0x1B, 0x1C, 0xD2, 0x11, 0x94, 0xF5, 0x00, 0xC0, 0x4F, 0xC2, 0x8A, 0xCA];
const HRTF_LIGHT: [u8; 16] = [0x42, 0x33, 0x41, 0xC2, 0x1B, 0x1C, 0xD2, 0x11, 0x94, 0xF5, 0x00, 0xC0, 0x4F, 0xC2, 0x8A, 0xCA];

/// guid3DAlgorithm の 16 バイトの中身。
///
/// # 契約
/// - 後: 0 は既定、DS3DALG_* はその算法、他は知られていない GUID @test(sake::guests dsoundseven::the_default_host_matches_windows)
///
/// 篩型で絞らない: GUID はどの値でも (比べるだけ)
#[flux_rs::spec(fn(&[u8; 16]) -> Algorithm)]
pub(super) const fn algorithm_of(guid: &[u8; 16]) -> Algorithm {
    match *guid {
        [0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0] => Algorithm::Default,
        NO_VIRTUALIZATION => Algorithm::NoVirtualization,
        HRTF_FULL | HRTF_LIGHT => Algorithm::Hrtf,
        _ => Algorithm::Unknown,
    }
}

/// CreateSoundBuffer が算法をどう扱うか。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Verdict {
    /// 算法に依らずバッファを作る。
    Accept,
    /// E_INVALIDARG。
    Invalid,
    /// Windows で測っていない組。
    Unmeasured,
}

/// 版 `version` の装置の CreateSoundBuffer が、DSBCAPS_CTRL3D の有無 `positional` と算法 `algorithm` をどう扱うか。
///
/// # 契約
/// - 後: 既定の算法はいつも受ける。7 の装置は知られていない GUID を読み捨て、DS3DALG_NO_VIRTUALIZATION は DSBCAPS_CTRL3D のあるときだけ受ける (Windows 実機 guest/dsoundseven.golden)。8 の装置は DSBCAPS_CTRL3D の無い算法を拒む (guest/dsound8.golden)。7 の装置の HRTF の算法と 8 の装置の DSBCAPS_CTRL3D の算法は測っていない @kani(dsound_algorithm_verdicts) @test(sake::guests dsoundseven::the_default_host_matches_windows) @test(sake::guests dsound8::the_default_host_matches_windows)
///
/// 篩型で絞らない: 版と算法はどの値でも (比べるだけ)
#[flux_rs::spec(fn(Version, bool, Algorithm) -> Verdict)]
pub(super) const fn verdict(version: Version, positional: bool, algorithm: Algorithm) -> Verdict {
    match (version, algorithm) {
        (Version::Seven | Version::Eight, Algorithm::Default) | (Version::Seven, Algorithm::Unknown) => Verdict::Accept,
        (Version::Seven, Algorithm::Hrtf) => Verdict::Unmeasured,
        (Version::Seven, Algorithm::NoVirtualization) => if positional { Verdict::Accept } else { Verdict::Invalid },
        (Version::Eight, Algorithm::NoVirtualization | Algorithm::Hrtf | Algorithm::Unknown) => if positional { Verdict::Unmeasured } else { Verdict::Invalid },
    }
}

/// 旗で頼まないと使えないバッファの制御。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Control {
    /// DSBCAPS_CTRLFREQUENCY。
    Frequency,
    /// DSBCAPS_CTRLPAN。
    Pan,
    /// DSBCAPS_CTRLVOLUME。
    Volume,
}

/// 旗 `flags` で作ったバッファが `control` を持つか。持たないバッファは、読むのも変えるのも DSERR_CONTROLUNAVAIL。
///
/// # 契約
/// - 後: 制御の旗のビットがあれば真 (Windows 実機 guest/dsdup8.golden) @test(sake::guests dsdup8::the_default_host_matches_windows) @kani(dsound_controls)
///
/// 篩型で絞らない: 旗はどの値でも (ビットを見るだけ)
#[flux_rs::spec(fn(u32, Control) -> bool)]
pub(super) const fn controllable(flags: u32, control: Control) -> bool {
    let bit = match control {
        Control::Frequency => 0x20,
        Control::Pan => 0x40,
        Control::Volume => 0x80,
    };
    flags & bit != 0
}
