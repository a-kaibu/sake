//! OS の版の比べ (VerSetConditionMask・VerifyVersionInfoW) の規則。Windows 実機 (guest/versionmask.golden) で測った。

/// 二つの 32 ビットで渡される 64 ビットの値。
#[derive(Clone, Copy, Debug)]
pub struct Halves {
    /// 下位。
    pub low: u32,
    /// 上位。
    pub high: u32,
}

/// 下位と上位をつないだ値。
///
/// # 契約
/// - 後: 上位を上の 32 ビットに置いた値 @test(sake::guests versionmask::the_default_host_matches_windows)
#[must_use]
pub fn joined(Halves { low, high }: Halves) -> u64 {
    u64::from(high).wrapping_shl(32) | u64::from(low)
}

/// VER_MINORVERSION。
pub const MINOR: u32 = 0x1;
/// VER_MAJORVERSION。
pub const MAJOR: u32 = 0x2;
/// VER_BUILDNUMBER。
pub const BUILD: u32 = 0x4;
/// VER_PLATFORMID。
pub const PLATFORM: u32 = 0x8;
/// VER_SERVICEPACKMINOR。
pub const SP_MINOR: u32 = 0x10;
/// VER_SERVICEPACKMAJOR。
pub const SP_MAJOR: u32 = 0x20;
/// 辞書の順で比べる欄 (上の位から)。種類のビット・条件の印の欄の番号・[`Requested`] の場所。
const RANKED: [(u32, u32, usize); 4] = [(MAJOR, 1, 0), (MINOR, 0, 1), (SP_MAJOR, 5, 4), (SP_MINOR, 4, 5)];
/// 辞書の順の比べを測った種類の印 (guest/versionmask.golden の m*・v*・q*・spminor*)。
const RANKED_TYPES: [u32; 4] = [MAJOR | MINOR, MAJOR | MINOR | SP_MAJOR, MAJOR | MINOR | SP_MAJOR | SP_MINOR, SP_MINOR];
/// VER_EQUAL。
pub const EQUAL: u8 = 1;
/// VER_GREATER_EQUAL。
pub const GREATER_EQUAL: u8 = 3;
/// 条件の印を組んだ印 (最上位のビット)。
pub const BUILT: u64 = 1 << 63;
/// 見せる版 (major・minor・build・プラットフォーム・サービスパックの major と minor)。
const SHOWN: [u32; 6] = [6, 2, 9200, 2, 0, 0];
/// VerSetConditionMask の値。
///
/// # 契約
/// - 拒む: 種類の印に 9 以上のビットがあれば (測っていない) `None`
/// - 後: 印が 0 なら `mask`。他は一番上のビットの番号 × 3 の場所へ `condition` の下の 3 ビットと最上位のビットを OR で足した値 (guest/versionmask.golden の bit*・major.cond*・minor_major・all・over・keep) @kani(version_condition_mask) @test(sake::guests versionmask::the_default_host_matches_windows)
#[must_use]
pub fn condition_mask(mask: u64, type_mask: u32, condition: u8) -> Option<u64> {
    if type_mask == 0 {
        return Some(mask);
    }
    if type_mask.wrapping_shr(9) != 0 {
        return None;
    }
    // 一番上のビットの番号 (0 から 8)。
    let index = 31_u32.wrapping_sub(type_mask.leading_zeros());
    let field = u64::from(condition & 7).wrapping_shl(index.wrapping_mul(3));
    Some(mask | field | BUILT)
}

/// 条件の印 `mask` の、種類のビットの番号 `index` の条件。
///
/// # 契約
/// - 後: `index` × 3 の場所の 3 ビット @kani(version_verify_answer)
#[must_use]
pub const fn condition_of(mask: u64, index: u32) -> u8 {
    let [field, ..] = (mask.wrapping_shr(index.wrapping_mul(3)) & 7).to_le_bytes();
    field
}

/// 求められた版の欄 (major・minor・build・プラットフォーム・サービスパックの major と minor)。
#[derive(Clone, Copy, Debug)]
pub struct Requested(pub [u32; 6]);

/// VerifyVersionInfoW の答え。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Verdict {
    /// 成り立つ (TRUE)。
    Holds,
    /// 成り立たない (FALSE と ERROR_OLD_WIN_VERSION)。
    Older,
    /// 種類の印が 0 (FALSE と ERROR_BAD_ARGUMENTS)。
    BadArguments,
}

/// 見せる版を種類の印 `type_mask` と条件の印 `mask` で `requested` と比べる。
///
/// # 契約
/// - 拒む: 測った形 (種類の印 0、major だけの条件 0 か等しいか以上、minor だけの条件 0、サービスパックの major だけの条件 0 か以上、ビルド番号だけの条件 0 か以上、プラットフォームだけの条件 0 か等しい、[`RANKED_TYPES`] の組の全部の以上) の他は `None`
/// - 後: 種類の印 0 は [`Verdict::BadArguments`]、major・minor・サービスパックの major の条件 0 は等しいか、ビルド番号とプラットフォームの条件 0 は [`Verdict::Older`]、他は見せる版 6.2.9200 (サービスパック 0.0) との比べ。組は (major, minor, サービスパックの major, minor) から選んだ欄の辞書の順 (guest/versionmask.golden) @kani(version_verify_answer) @test(sake::guests versionmask::the_default_host_matches_windows)
#[must_use]
pub fn verdict(type_mask: u32, mask: u64, requested: Requested) -> Option<Verdict> {
    let [major, _, build, platform, _, _] = requested.0;
    let [shown_major, _, shown_build, shown_platform, _, _] = SHOWN;
    let [_, shown_minor, _, _, shown_sp_major, _] = SHOWN;
    let [_, minor, _, _, sp_major, _] = requested.0;
    let holds = match type_mask {
        0 => return Some(Verdict::BadArguments),
        // 一つの版の欄の条件 0 は、等しいかを比べる (guest/procinfo.golden の botha・bothw)。
        MAJOR => match condition_of(mask, 1) {
            0 | EQUAL => major == shown_major,
            GREATER_EQUAL => shown_major >= major,
            _ => return None,
        },
        MINOR => match condition_of(mask, 0) {
            0 => minor == shown_minor,
            _ => return None,
        },
        SP_MAJOR => match condition_of(mask, 5) {
            0 => sp_major == shown_sp_major,
            GREATER_EQUAL => shown_sp_major >= sp_major,
            _ => return None,
        },
        // ビルド番号とプラットフォームの条件 0 は、値によらず成り立たない。
        BUILD => match condition_of(mask, 2) {
            0 => false,
            GREATER_EQUAL => shown_build >= build,
            _ => return None,
        },
        PLATFORM => match condition_of(mask, 3) {
            0 => false,
            EQUAL => platform == shown_platform,
            _ => return None,
        },
        _ if RANKED_TYPES.contains(&type_mask) => ranked_holds(type_mask, mask, &requested)?,
        _ => return None,
    };
    Some(if holds { Verdict::Holds } else { Verdict::Older })
}

/// 種類の印 `type_mask` が選ぶ [`RANKED`] の欄を上の位から比べ、見せる版が `requested` 以上か。選んだ欄の条件が全部
/// 「以上」でなければ `None`。
///
/// # 契約
/// - 拒む: 選んだ欄に「以上」でない条件があれば `None`
/// - 後: 選んだ欄の (見せる版) >= (求める版) の辞書の順の答え (guest/versionmask.golden の q*) @kani(version_verify_answer)
fn ranked_holds(type_mask: u32, mask: u64, requested: &Requested) -> Option<bool> {
    for (bit, field, place) in RANKED {
        if type_mask & bit == 0 {
            continue;
        }
        if condition_of(mask, field) != GREATER_EQUAL {
            return None;
        }
        let (shown, wanted) = (SHOWN.get(place).copied()?, requested.0.get(place).copied()?);
        if shown != wanted {
            return Some(shown > wanted);
        }
    }
    Some(true)
}

pub mod calls;
pub mod info;
pub mod verify;
#[cfg(kani)]
mod proofs;
#[cfg(test)]
mod tests;
