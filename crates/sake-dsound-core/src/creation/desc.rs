//! CreateSoundBuffer が受ける DSBUFFERDESC と、版ごとの違い — Windows 実機 guest/dsound8.golden・guest/dsdesc.golden。

use sake_winapi::word::Word;

use crate::object::Version;
use crate::result::{DS_NO_VIRTUALIZATION, DS_OK};

/// 版 `version` の装置の、一次バッファか `primary` のバッファが IDirectSoundBuffer8 か。
///
/// # 契約
/// - 後: 8 の装置の二次バッファだけが真 (Windows 実機 guest/dsound8.golden の second-qi-dsb8・second14-qi-dsb8。一次バッファへの照会は測っておらず照会で止める) @test(sake::guests dsound8::the_default_host_matches_windows) @kani(dsound_buffer8)
#[must_use]
pub const fn buffer8(version: Version, primary: bool) -> bool {
    match version {
        Version::Seven => false,
        Version::Eight => !primary,
    }
}

/// CreateSoundBuffer の DSBUFFERDESC の大きさへの答え。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DescShape {
    /// DirectX 7 までの 0x14 バイト。
    Short,
    /// guid3DAlgorithm のある 0x24 バイト。
    WithAlgorithm,
}

/// DSBUFFERDESC の大きさへの答え。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Desc {
    /// 受ける形。
    Taken(DescShape),
    /// 出力先に触れずに E_INVALIDARG。
    Refused,
    /// Windows で測っていない。
    Unmeasured,
}

/// 番地の幅 `width` の DSBUFFERDESC の大きさ `size` の形。x64 は lpwfxFormat が 8 バイトで、0x18 が DirectX 7 の形、0x28 が
/// guid3DAlgorithm のある形。
///
/// # 契約
/// - 後: 32 ビットは [`desc_shape`]、x64 は 0x18 が `Short`、0x28 が `WithAlgorithm`、他は `Unmeasured` @test(a_wide_description_has_the_two_sizes)
#[must_use]
pub const fn desc_shape_at(version: Version, width: Word, size: u32) -> Desc {
    match (width, size) {
        (Word::Narrow, _) => desc_shape(version, size),
        (Word::Wide, 0x18) => Desc::Taken(DescShape::Short),
        (Word::Wide, 0x28) => Desc::Taken(DescShape::WithAlgorithm),
        (Word::Wide, _) => Desc::Unmeasured,
    }
}

/// guid3DAlgorithm の場所。
#[must_use]
pub const fn algorithm_place(width: Word) -> u32 {
    match width {
        Word::Narrow => 0x14,
        Word::Wide => 0x18,
    }
}

/// CreateSoundBuffer が受ける DSBUFFERDESC の大きさ `size` の形 (装置の版で違うのは断る大きさ)。
///
/// # 契約
/// - 後: 0x14 と 0x24 は `Taken` の `Short` と `WithAlgorithm` (Windows 実機 guest/dsound8.golden の primary-14・primary-24・second-14・second-24、guest/dsdesc.golden の uncoop.second、 guest/dsdesc7.golden の second.14・second.24、guest/dsoundseven.golden の second.short・second.zero)、7 の装置の 0x20 と 0x28 は `Refused` (guest/dsdesc7.golden の second.20・second.28)、他は `Unmeasured` @test(sake::guests dsound8::the_default_host_matches_windows) @test(sake::guests dsdesc7::the_default_host_matches_windows) @test(sake::guests dsoundseven::the_default_host_matches_windows) @kani(dsound_desc_shape)
#[must_use]
pub const fn desc_shape(version: Version, size: u32) -> Desc {
    match (version, size) {
        (Version::Seven | Version::Eight, 0x14) => Desc::Taken(DescShape::Short),
        (Version::Seven | Version::Eight, 0x24) => Desc::Taken(DescShape::WithAlgorithm),
        (Version::Seven, 0x20 | 0x28) => Desc::Refused,
        (Version::Seven | Version::Eight, _) => Desc::Unmeasured,
    }
}

/// DSBCAPS_PRIMARYBUFFER
pub const PRIMARYBUFFER: u32 = 0x1;

/// 一次バッファの旗の組への答え。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PrimaryFlags {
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
#[must_use]
pub const fn primary_flags(shape: DescShape, flags: u32) -> PrimaryFlags {
    if flags & !(PRIMARY_REFUSED | PRIMARY_TAKEN | PRIMARY_WITH_ALGORITHM) != 0 {
        return PrimaryFlags::Unmeasured;
    }
    let deferred = match shape {
        DescShape::Short => flags & PRIMARY_WITH_ALGORITHM != 0,
        DescShape::WithAlgorithm => false,
    };
    if flags & PRIMARY_REFUSED != 0 || deferred { PrimaryFlags::Refused } else { PrimaryFlags::Made }
}

/// guid3DAlgorithm の中身。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Algorithm {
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
#[must_use]
pub const fn algorithm_of(guid: &[u8; 16]) -> Algorithm {
    match *guid {
        [0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0] => Algorithm::Default,
        NO_VIRTUALIZATION => Algorithm::NoVirtualization,
        HRTF_FULL | HRTF_LIGHT => Algorithm::Hrtf,
        _ => Algorithm::Unknown,
    }
}

/// DSBCAPS_CTRL3D
const CTRL3D: u32 = 0x10;
/// DSBCAPS_LOCDEFER
const LOCDEFER: u32 = 0x4_0000;

/// 作ったバッファが、頼まれた HRTF を使えないことをどこで知らせるか。
#[derive(Clone, Copy, Debug, PartialEq, Eq, sake_save::Save)]
pub enum Fallback {
    /// 知らせない (HRTF を頼まれていない)。
    Silent,
    /// CreateSoundBuffer の答えで知らせる。
    AtCreation,
    /// 置き場所を後で決めるバッファ (LOCDEFER) は、Play の答えで毎回知らせる。
    AtPlay,
}

impl Fallback {
    /// CreateSoundBuffer の成功の答え。
    #[must_use]
    pub const fn created(self) -> u32 {
        match self {
            Self::AtCreation => DS_NO_VIRTUALIZATION,
            Self::Silent | Self::AtPlay => DS_OK,
        }
    }

    /// Play の成功の答え。
    #[must_use]
    pub const fn played(self) -> u32 {
        match self {
            Self::AtPlay => DS_NO_VIRTUALIZATION,
            Self::Silent | Self::AtCreation => DS_OK,
        }
    }
}

/// CreateSoundBuffer が算法をどう扱うか。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Verdict {
    /// バッファを作る。
    Accept(Fallback),
    /// E_INVALIDARG。
    Invalid,
}

/// DSBCAPS の旗 `flags` のバッファに算法 `algorithm` を頼んだときの扱い。7 と 8 の装置で同じ。
///
/// # 契約
/// - 後: 既定と知られていない GUID はいつも受ける。DS3DALG_* は、DSBCAPS_CTRL3D のある二次バッファだけが受け、他は E_INVALIDARG。HRTF は仮想化なしになり、LOCDEFER でなければ作成で、LOCDEFER なら Play で知らせる (Windows 実機 guest/dsoundalg.golden) @kani(dsound_algorithm_verdicts) @test(sake::guests dsoundalg::the_default_host_matches_windows)
#[must_use]
pub const fn verdict(flags: u32, algorithm: Algorithm) -> Verdict {
    let spatial = flags & PRIMARYBUFFER == 0 && flags & CTRL3D != 0;
    match algorithm {
        Algorithm::Default | Algorithm::Unknown => Verdict::Accept(Fallback::Silent),
        Algorithm::NoVirtualization => if spatial { Verdict::Accept(Fallback::Silent) } else { Verdict::Invalid },
        Algorithm::Hrtf => {
            if !spatial {
                Verdict::Invalid
            } else if flags & LOCDEFER != 0 {
                Verdict::Accept(Fallback::AtPlay)
            } else {
                Verdict::Accept(Fallback::AtCreation)
            }
        }
    }
}
