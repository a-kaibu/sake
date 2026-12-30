//! バッファの方法が何を受けるか: 一次バッファの協調レベルと、制御の旗。

use crate::result::{DSERR_PRIOLEVELNEEDED, DS_OK};

/// 協調レベルごとの、一次バッファの SetFormat と Lock の答え。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PrimaryAccess {
    /// SetFormat の答え (DS_OK なら形式を覚える)。
    pub set_format: u32,
    /// Lock の答え。
    pub lock: u32,
}

/// 協調レベル `level` (0 は据えていない) の装置の一次バッファの答え。
///
/// # 契約
/// - 拒む: 4 (DSSCL_WRITEPRIMARY) 以上は `None` (測っていない)
/// - 後: SetFormat は 0 と 1 (DSSCL_NORMAL) なら DSERR_PRIOLEVELNEEDED、2 と 3 なら DS_OK。Lock はどれも DSERR_PRIOLEVELNEEDED @kani(dsound_primary_access) @test(sake::guests dsprimary::the_default_host_matches_windows)
#[must_use]
pub const fn primary_access(level: u32) -> Option<PrimaryAccess> {
    match level {
        0 | 1 => Some(PrimaryAccess { set_format: DSERR_PRIOLEVELNEEDED, lock: DSERR_PRIOLEVELNEEDED }),
        2 | 3 => Some(PrimaryAccess { set_format: DS_OK, lock: DSERR_PRIOLEVELNEEDED }),
        _ => None,
    }
}

/// 旗で頼まないと使えないバッファの制御。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Control {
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
#[must_use]
pub const fn controllable(flags: u32, control: Control) -> bool {
    let bit = match control {
        Control::Frequency => 0x20,
        Control::Pan => 0x40,
        Control::Volume => 0x80,
    };
    flags & bit != 0
}
