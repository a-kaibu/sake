//! WideCharToMultiByte のフラグ。WC_COMPOSITECHECK (基底の文字と非スペーシング文字の組を合成済みの文字にしてから
//! 変える) は、列に結合する記号 (CT_CTYPE3 が C3_NONSPACING で C3_ALPHA でない単位。両方を持つのは U+00E9 などの
//! 合成済みの文字) が無ければフラグ無しと同じ (guest/compcheck.golden の diff.200・diff.220 が無い)。一文字だけの列も、
//! 結合する記号を含めてフラグ無しと同じ (guest/cp932.golden に flag.wc の行が無い)。合成の表は測っていないので、前に
//! 文字のある結合する記号を含む列は止める。似た文字に置き換えるかは
//! [`WcFlags::best_fit`] でだけ読め、それが列を確かめる (フィールドは外から読めない)。

use crate::win::cases::Kernel32Case;
use crate::win::api::unsupported;
use crate::win::kernel32::ctype::{C3_ALPHA, C3_NONSPACING, ctype3};
use crate::end::End;

/// WC_COMPOSITECHECK。
const WC_COMPOSITECHECK: u32 = 0x200;
/// WC_SEPCHARS (合成できない組を別の文字として変える。既定)。
const WC_SEPCHARS: u32 = 0x20;
/// WC_NO_BEST_FIT_CHARS。
const WC_NO_BEST_FIT_CHARS: u32 = 0x400;

/// 読んだフラグ。
pub(super) struct WcFlags {
    /// 似た文字に置き換えるか。
    best_fit: bool,
    /// WC_COMPOSITECHECK か。
    composite: bool,
}

/// フラグを読む。
///
/// # 契約
/// - 拒む: 測っていないフラグは `Unsupported`
/// - 後: 測った誤ったフラグ (1・2・4・0x8・0x10・0x20・0x40・0x80・0x100・0x480・0x800・0x2A0・0x80000000) なら `Ok(None)`、他は読んだフラグ @test(sake::guests cp932::the_default_host_matches_windows) @test(sake::guests compcheck::the_default_host_matches_windows) @test(sake::guests western::the_default_host_matches_windows)
///
/// 篩型で絞らない: 語はどの値でも (ゲストとの間で移すだけ)
#[flux_rs::spec(fn(&str, u32) -> Result<Option<WcFlags>, End>)]
pub(super) fn read(api: &'static str, flags: u32) -> Result<Option<WcFlags>, End> {
    match flags {
        0 => Ok(Some(WcFlags { best_fit: true, composite: false })),
        WC_NO_BEST_FIT_CHARS => Ok(Some(WcFlags { best_fit: false, composite: false })),
        WC_COMPOSITECHECK | 0x220 => Ok(Some(WcFlags { best_fit: true, composite: true })),
        0x600 => Ok(Some(WcFlags { best_fit: false, composite: true })),
        1 | 2 | 4 | 0x8 | 0x10 | WC_SEPCHARS | 0x40 | 0x80 | 0x100 | 0x480 | 0x800 | 0x2A0 | 0x8000_0000 => Ok(None),
        _ => Err(unsupported(api, Kernel32Case::UnmeasuredFlagOnWindows)),
    }
}

impl WcFlags {
    /// 列 `units` を変えるとき、似た文字に置き換えるか。
    ///
    /// # 契約
    /// - 拒む: WC_COMPOSITECHECK で、前に文字のある結合する記号を含む列なら `Unsupported`
    /// - 後: 似た文字に置き換えるか @test(sake::guests compcheck::the_default_host_matches_windows) @test(sake::guests cp932::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 切れ端はどの長さでも (読み書きするだけ)
    #[flux_rs::spec(fn(&Self, &str, &[u16]) -> Result<bool, End>)]
    pub(super) fn best_fit(&self, api: &'static str, units: &[u16]) -> Result<bool, End> {
        if self.composite && units.iter().skip(1).any(|&unit| ctype3(unit) & (C3_NONSPACING | C3_ALPHA) == C3_NONSPACING) {
            return Err(unsupported(api, Kernel32Case::CompositeCheckCombining));
        }
        Ok(self.best_fit)
    }
}
