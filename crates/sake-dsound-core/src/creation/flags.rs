//! CreateSoundBuffer が DSBUFFERDESC の旗をどう扱うか — Windows 実機 guest/dsoundrest.golden・guest/dsdesc.golden。

#[cfg(kani)]
mod proofs;

use super::desc::{DescShape, PRIMARYBUFFER};
use crate::object::Version;
use crate::result::{DSERR_BUFFERTOOSMALL, DSERR_DS8_REQUIRED, E_INVALIDARG, E_NOTIMPL};

/// DSBCAPS_STATIC
const STATIC: u32 = 0x2;
/// DSBCAPS_LOCHARDWARE
const LOCHARDWARE: u32 = 0x4;
/// DSBCAPS_LOCSOFTWARE
const LOCSOFTWARE: u32 = 0x8;
/// DSBCAPS_CTRL3D
const CTRL3D: u32 = 0x10;
/// DSBCAPS_CTRLFREQUENCY
const CTRLFREQUENCY: u32 = 0x20;
/// DSBCAPS_CTRLPAN
const CTRLPAN: u32 = 0x40;
/// DSBCAPS_CTRLVOLUME
const CTRLVOLUME: u32 = 0x80;
/// DSBCAPS_CTRLPOSITIONNOTIFY
const CTRLPOSITIONNOTIFY: u32 = 0x100;
/// DSBCAPS_CTRLFX
const CTRLFX: u32 = 0x200;
/// 8 の装置の二次バッファだけが受ける、効果と同じ扱いの旗。
const EIGHT_ONLY: u32 = 0x2000;
/// DSBCAPS_STICKYFOCUS
const STICKYFOCUS: u32 = 0x4000;
/// DSBCAPS_GLOBALFOCUS
const GLOBALFOCUS: u32 = 0x8000;
/// DSBCAPS_GETCURRENTPOSITION2
const GETCURRENTPOSITION2: u32 = 0x1_0000;
/// DSBCAPS_LOCDEFER
const LOCDEFER: u32 = 0x4_0000;
/// DSBCAPS_TRUEPLAYPOSITION
const TRUEPLAYPOSITION: u32 = 0x8_0000;

/// 受ける旗の全部。
const KNOWN: u32 = PRIMARYBUFFER
    | STATIC
    | LOCHARDWARE
    | LOCSOFTWARE
    | CTRL3D
    | CTRLFREQUENCY
    | CTRLPAN
    | CTRLVOLUME
    | CTRLPOSITIONNOTIFY
    | CTRLFX
    | EIGHT_ONLY
    | STICKYFOCUS
    | GLOBALFOCUS
    | GETCURRENTPOSITION2
    | LOCDEFER
    | TRUEPLAYPOSITION;
/// 一次バッファで拒む旗。
const PRIMARY_REFUSED: u32 = STATIC | CTRLFREQUENCY | CTRLPOSITIONNOTIFY | CTRLFX | EIGHT_ONLY | GLOBALFOCUS;
/// 効果を使う旗。
const EFFECTS: u32 = CTRLFX | EIGHT_ONLY;
/// CTRLFX の二次バッファの最小の長さ (ミリ秒)。
const EFFECT_MILLIS: u64 = 150;

/// 断るときの答え。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Refusal {
    /// 出力先に触れない。
    Untouched(u32),
    /// 出力先に NULL を書く。
    Cleared(u32),
}

/// 旗を調べる相手。
#[derive(Clone, Copy, Debug)]
pub struct Asked {
    /// 装置の版。
    pub version: Version,
    /// DSBUFFERDESC の形。
    pub shape: DescShape,
    /// DSBCAPS の旗。
    pub flags: u32,
}

/// 記述の残りを読む前に、旗だけで決まる断り。
///
/// # 契約
/// - 後: 定義の無い旗、LOCHARDWARE と LOCSOFTWARE の両方、LOCDEFER と置き場所の旗の組は E_INVALIDARG。一次バッファは STATIC・CTRLFREQUENCY・CTRLPOSITIONNOTIFY・CTRLFX・0x2000・GLOBALFOCUS と、0x14 バイトの形の LOCDEFER も E_INVALIDARG。二次バッファは、8 の装置が CTRL3D と CTRLPAN の組を E_INVALIDARG に、7 の装置が CTRLFX と 0x2000 を DSERR_DS8_REQUIRED にする。どれも出力先に触れない @kani(dsound_buffer_flags) @test(sake::guests dsoundrest::the_default_host_matches_windows) @test(sake::guests dsdesc::the_default_host_matches_windows)
#[must_use]
pub const fn flag_refusal(Asked { version, shape, flags }: Asked) -> Option<Refusal> {
    let placed = flags & (LOCHARDWARE | LOCSOFTWARE);
    let conflicting = placed == LOCHARDWARE | LOCSOFTWARE || (flags & LOCDEFER != 0 && placed != 0);
    if flags & !KNOWN != 0 || conflicting {
        return Some(Refusal::Untouched(E_INVALIDARG));
    }
    let invalid = if flags & PRIMARYBUFFER != 0 {
        flags & PRIMARY_REFUSED != 0 || (flags & LOCDEFER != 0 && matches!(shape, DescShape::Short))
    } else {
        matches!(version, Version::Eight) && flags & (CTRL3D | CTRLPAN) == CTRL3D | CTRLPAN
    };
    if invalid {
        return Some(Refusal::Untouched(E_INVALIDARG));
    }
    if matches!(version, Version::Seven) && flags & EFFECTS != 0 {
        return Some(Refusal::Untouched(DSERR_DS8_REQUIRED));
    }
    None
}

/// 形式の読めた二次バッファの大きさ。
#[derive(Clone, Copy, Debug)]
pub struct Sized {
    /// DSBCAPS の旗。
    pub flags: u32,
    /// 頼まれたバイト数。
    pub bytes: u32,
    /// 形式の一秒のサンプル数。
    pub rate: u32,
    /// 形式のブロックのバイト数。
    pub align: u16,
}

/// 8 の装置の効果を使うバッファの、形式を読んだ後の断り。
///
/// # 契約
/// - 後: CTRLFX で 150 ミリ秒分 (サンプルは切り捨て) より短ければ DSERR_BUFFERTOOSMALL で出力先に触れない。そうでなく効果の旗と LOCHARDWARE があれば E_NOTIMPL で出力先に NULL を書く @kani(dsound_effect_sizes) @test(sake::guests dsoundrest::the_default_host_matches_windows)
#[must_use]
pub fn effect_refusal(Sized { flags, bytes, rate, align }: Sized) -> Option<Refusal> {
    if flags & EFFECTS == 0 {
        return None;
    }
    let least = u64::from(rate).saturating_mul(EFFECT_MILLIS).wrapping_div(1000).saturating_mul(u64::from(align));
    if flags & CTRLFX != 0 && u64::from(bytes) < least {
        return Some(Refusal::Untouched(DSERR_BUFFERTOOSMALL));
    }
    (flags & LOCHARDWARE != 0).then_some(Refusal::Cleared(E_NOTIMPL))
}
