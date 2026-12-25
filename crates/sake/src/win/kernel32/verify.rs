//! OS の版の比べ (kernel32 の `VerSetConditionMask`・`VerifyVersionInfoW`)。
//!
//! Windows 実機 (guest/versionmask.golden、808) で測った規則:
//!
//! - VerSetConditionMask は種類の印の一番上のビット (0 から 8) の番号の 3 倍の場所に、条件の下の 3 ビットを前の値へ OR で
//!   足し、最上位のビット (63) を立てる。種類の印が 0 なら前の値のまま。最後のエラーは変えない。
//! - VerifyVersionInfoW は、互換の宣言の無い実行ファイルに見せる版 6.2.9200 (GetVersionExA と同じ、[`super::version`]) と
//!   比べる。成り立てば TRUE で最後のエラーを変えず、成り立たなければ FALSE と ERROR_OLD_WIN_VERSION。種類の印が 0 なら
//!   FALSE と ERROR_BAD_ARGUMENTS。比べる欄の条件が 0 なら比べない (TRUE)。major・minor・サービスパックの major・minor の
//!   どれかの組を全部「以上」で比べるときは、選んだ欄をこの順の辞書の順で比べる (6.1 SP9.9 は 6.2 SP0.0 以下)。

#[cfg(kani)]
mod proofs;

use crate::end::End;
use crate::guest::Va;
use crate::win::Reply;
use crate::win::abi::{self, Guest};
use crate::win::api::{Api, FALSE, TRUE, api, unsupported};
use crate::win::cases::Kernel32Case;
use crate::win::ctx::Ctx;
use crate::win::error::WinError;
use crate::win::kernel32::Kernel32;

/// OS の版の比べの関数。
pub static APIS: [Api; 2] = [
    api!(Kernel32, "VerSetConditionMask", ver_set_condition_mask),
    api!(Kernel32, "VerifyVersionInfoW", verify_version_info_w),
];

/// VER_MINORVERSION。
const MINOR: u32 = 0x1;
/// VER_MAJORVERSION。
const MAJOR: u32 = 0x2;
/// VER_BUILDNUMBER。
const BUILD: u32 = 0x4;
/// VER_PLATFORMID。
const PLATFORM: u32 = 0x8;
/// VER_SERVICEPACKMINOR。
const SP_MINOR: u32 = 0x10;
/// VER_SERVICEPACKMAJOR。
const SP_MAJOR: u32 = 0x20;
/// 辞書の順で比べる欄 (上の位から)。種類のビット・条件の印の欄の番号・[`Requested`] の場所。
const RANKED: [(u32, u32, usize); 4] = [(MAJOR, 1, 0), (MINOR, 0, 1), (SP_MAJOR, 5, 4), (SP_MINOR, 4, 5)];
/// 辞書の順の比べを測った種類の印 (guest/versionmask.golden の m*・v*・q*・spminor*)。
const RANKED_TYPES: [u32; 4] = [MAJOR | MINOR, MAJOR | MINOR | SP_MAJOR, MAJOR | MINOR | SP_MAJOR | SP_MINOR, SP_MINOR];
/// VER_EQUAL。
const EQUAL: u8 = 1;
/// VER_GREATER_EQUAL。
const GREATER_EQUAL: u8 = 3;
/// 条件の印を組んだ印 (最上位のビット)。
const BUILT: u64 = 1 << 63;
/// 見せる版 (major・minor・build・プラットフォーム・サービスパックの major と minor)。
const SHOWN: Requested = [6, 2, 9200, 2, 0, 0];
/// OSVERSIONINFOEXW の大きさ。
const OSVERSIONINFOEXW_LEN: u32 = 284;
/// OSVERSIONINFOEXA の大きさ (VerifyVersionInfoW も受け取る。guest/versionmask.golden の size156)。
const OSVERSIONINFOEXA_LEN: u32 = 156;
/// OSVERSIONINFOEXW の wServicePackMajor の場所 (wServicePackMinor が続く)。
const SP_AT: u32 = 276;

/// VerSetConditionMask の値。
///
/// # 契約
/// - 拒む: 種類の印に 9 以上のビットがあれば (測っていない) `None`
/// - 後: 印が 0 なら `mask`。他は一番上のビットの番号 × 3 の場所へ `condition` の下の 3 ビットと最上位のビットを OR で足した値 (guest/versionmask.golden の bit*・major.cond*・minor_major・all・over・keep) @kani(version_condition_mask) @test(sake::guests versionmask::the_default_host_matches_windows)
///
/// 篩型で絞らない: 印と値はどの値でも (ビットを足すだけ)
#[flux_rs::spec(fn(u64, u32, u8) -> Option<u64>)]
fn condition_mask(mask: u64, type_mask: u32, condition: u8) -> Option<u64> {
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
///
/// 篩型で絞らない: 値はどの値でも (ビットを取り出すだけ)
#[flux_rs::spec(fn(u64, u32) -> u8)]
const fn condition_of(mask: u64, index: u32) -> u8 {
    let [field, ..] = (mask.wrapping_shr(index.wrapping_mul(3)) & 7).to_le_bytes();
    field
}

/// 求められた版の欄 (major・minor・build・プラットフォーム・サービスパックの major と minor)。
pub(super) type Requested = [u32; 6];

/// VerifyVersionInfoW の答え。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Verdict {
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
/// - 拒む: 測った形 (種類の印 0、major だけの等しいか条件 0、ビルド番号だけの以上、プラットフォームだけの等しい、[`RANKED_TYPES`] の組の全部の以上) の他は `None`
/// - 後: 種類の印 0 は [`Verdict::BadArguments`]、条件 0 は [`Verdict::Holds`]、他は見せる版 6.2.9200 (サービスパック 0.0) との比べ。組は (major, minor, サービスパックの major, minor) から選んだ欄の辞書の順 (guest/versionmask.golden) @kani(version_verify_answer) @test(sake::guests versionmask::the_default_host_matches_windows)
///
/// 篩型で絞らない: 引数はどの値でも (比べるだけ)
#[flux_rs::spec(fn(u32, u64, [u32; 6]) -> Option<Verdict>)]
pub(super) fn verdict(type_mask: u32, mask: u64, requested: Requested) -> Option<Verdict> {
    let [major, _, build, platform, _, _] = requested;
    let [shown_major, _, shown_build, shown_platform, _, _] = SHOWN;
    let holds = match type_mask {
        0 => return Some(Verdict::BadArguments),
        MAJOR => match condition_of(mask, 1) {
            0 => true,
            EQUAL => major == shown_major,
            _ => return None,
        },
        BUILD => match condition_of(mask, 2) {
            GREATER_EQUAL => shown_build >= build,
            _ => return None,
        },
        PLATFORM => match condition_of(mask, 3) {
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
///
/// 篩型で絞らない: 引数はどの値でも (比べるだけ)
#[flux_rs::spec(fn(u32, u64, &[u32; 6]) -> Option<bool>)]
fn ranked_holds(type_mask: u32, mask: u64, requested: &Requested) -> Option<bool> {
    for (bit, field, place) in RANKED {
        if type_mask & bit == 0 {
            continue;
        }
        if condition_of(mask, field) != GREATER_EQUAL {
            return None;
        }
        let (shown, wanted) = (SHOWN.get(place).copied()?, requested.get(place).copied()?);
        if shown != wanted {
            return Some(shown > wanted);
        }
    }
    Some(true)
}

/// `VerSetConditionMask(条件の印 (64 ビット), 種類の印, 条件)`。
///
/// # 契約
/// - 拒む: [`condition_mask`] の拒むものは `Unsupported`
/// - 後: [`condition_mask`] の値を EDX:EAX で返し、最後のエラーを変えない @test(sake::guests versionmask::the_default_host_matches_windows)
/// - 変える: なし
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, (u32, u32, u32, u32)) -> Result<Reply, End>)]
fn ver_set_condition_mask(_: &mut Ctx<'_, '_, Kernel32>, (low, high, type_mask, condition): (u32, u32, u32, u32)) -> Result<Reply, End> {
    // 条件は BYTE の引数 (積んだ 4 バイトの下の 1 バイト)。
    let [condition, ..] = condition.to_le_bytes();
    let mask = u64::from(high).wrapping_shl(32) | u64::from(low);
    condition_mask(mask, type_mask, condition).map(Reply::Return64).ok_or(unsupported("VerSetConditionMask", Kernel32Case::UnmeasuredVersionType))
}

/// `VerifyVersionInfoW(OSVERSIONINFOEXW, 種類の印, 条件の印 (64 ビット))`。
///
/// # 契約
/// - 拒む: OSVERSIONINFOEXW・OSVERSIONINFOEXA の他の大きさ、OSVERSIONINFOEXA でサービスパックを比べる、読めない構造、[`verdict`] の拒むものは `Unsupported`
/// - 後: [`verdict`] が成り立てば TRUE で最後のエラーを変えない。成り立たなければ FALSE と ERROR_OLD_WIN_VERSION、種類の印 0 は FALSE と ERROR_BAD_ARGUMENTS (guest/versionmask.golden) @test(sake::guests versionmask::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 最後のエラーを書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, (u32, u32, u32, u32)) -> Result<Reply, End>)]
fn verify_version_info_w(ctx: &mut Ctx<'_, '_, Kernel32>, (info, type_mask, low, high): (u32, u32, u32, u32)) -> Result<Reply, End> {
    const API: &str = "VerifyVersionInfoW";
    let mut head = [0u8; 20];
    abi::read_into(ctx.process(), ctx.env(), Va::new(info), &mut head).or_unsupported(API, Kernel32Case::UnreadablePlace)?;
    let [s0, s1, s2, s3, m0, m1, m2, m3, n0, n1, n2, n3, b0, b1, b2, b3, p0, p1, p2, p3] = head;
    let size = u32::from_le_bytes([s0, s1, s2, s3]);
    let [sp_major, sp_minor] = match size {
        OSVERSIONINFOEXW_LEN => {
            let mut bytes = [0u8; 4];
            abi::read_into(ctx.process(), ctx.env(), Va::new(info).wrapping_add(SP_AT), &mut bytes).or_unsupported(API, Kernel32Case::UnreadablePlace)?;
            let [a0, a1, i0, i1] = bytes;
            [u32::from(u16::from_le_bytes([a0, a1])), u32::from(u16::from_le_bytes([i0, i1]))]
        }
        OSVERSIONINFOEXA_LEN if type_mask & (SP_MAJOR | SP_MINOR) == 0 => [0, 0],
        _ => return Err(unsupported(API, Kernel32Case::UnmeasuredVersionInfoSize)),
    };
    let requested = [u32::from_le_bytes([m0, m1, m2, m3]), u32::from_le_bytes([n0, n1, n2, n3]), u32::from_le_bytes([b0, b1, b2, b3]), u32::from_le_bytes([p0, p1, p2, p3]), sp_major, sp_minor];
    let mask = u64::from(high).wrapping_shl(32) | u64::from(low);
    match verdict(type_mask, mask, requested).ok_or(unsupported(API, Kernel32Case::UnmeasuredVersionComparison))? {
        Verdict::Holds => Ok(Reply::Return(TRUE)),
        Verdict::Older => ctx.fail(WinError::OLD_WIN_VERSION, FALSE),
        Verdict::BadArguments => ctx.fail(WinError::BAD_ARGUMENTS, FALSE),
    }
}
