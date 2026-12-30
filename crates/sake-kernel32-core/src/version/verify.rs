//! OS の版の比べ (kernel32 の `VerSetConditionMask`・`VerifyVersionInfoW`)。
//!
//! Windows 実機 (guest/versionmask.golden、808) で測った規則:
//!
//! - VerSetConditionMask は種類の印の一番上のビット (0 から 8) の番号の 3 倍の場所に、条件の下の 3 ビットを前の値へ OR で
//!   足し、最上位のビット (63) を立てる。種類の印が 0 なら前の値のまま。最後のエラーは変えない。
//! - VerifyVersionInfoW は、互換の宣言の無い実行ファイルに見せる版 6.2.9200 (GetVersionExA と同じ、`sake::win::kernel32::version`) と
//!   比べる。成り立てば TRUE で最後のエラーを変えず、成り立たなければ FALSE と ERROR_OLD_WIN_VERSION。種類の印が 0 なら
//!   FALSE と ERROR_BAD_ARGUMENTS。比べる欄の条件が 0 なら比べない (TRUE)。major・minor・サービスパックの major・minor の
//!   どれかの組を全部「以上」で比べるときは、選んだ欄をこの順の辞書の順で比べる (6.1 SP9.9 は 6.2 SP0.0 以下)。

use sake_winapi::args::{Flags, Number};
use sake_winapi::error::WinError;
use sake_winapi::guest::{Guest, OrFault as _, Va};
use sake_winapi::step::{Answer, Halt};

use crate::cases::Kernel32Case;
use crate::version::{Halves, Requested, SP_MAJOR, SP_MINOR, Verdict, condition_mask, joined, verdict};
use crate::word::{FALSE, TRUE};

#[cfg(test)]
mod tests;

/// OSVERSIONINFOEXW の大きさ。
const OSVERSIONINFOEXW_LEN: u32 = 284;
/// OSVERSIONINFOEXA の大きさ (VerifyVersionInfoW も受け取る。guest/versionmask.golden の size156)。
const OSVERSIONINFOEXA_LEN: u32 = 156;
/// OSVERSIONINFOEXW の wServicePackMajor の場所 (wServicePackMinor が続く)。
const SP_AT: u32 = 276;

/// `VerSetConditionMask(条件の印 (64 ビット), 種類の印, 条件)`。
///
/// # 契約
/// - 拒む: [`condition_mask`] の拒むもの
/// - 後: [`condition_mask`] の値を EDX:EAX で返し、最後のエラーを変えない @test(sake::guests versionmask::the_default_host_matches_windows)
///
/// # Errors
/// 上の拒むもの。
pub fn ver_set_condition_mask(_: Guest<'_>, (low, high, type_mask, condition): (Number, Number, Flags, Flags)) -> Result<Answer, Halt> {
    // 条件は BYTE の引数 (積んだ 4 バイトの下の 1 バイト)。
    let [condition, ..] = condition.0.to_le_bytes();
    let mask = joined(Halves { low: low.0, high: high.0 });
    let next = condition_mask(mask, type_mask.0, condition).ok_or_else(|| Halt::Refused(Kernel32Case::UnmeasuredVersionType.into()))?;
    Ok(Answer::wide(None, next))
}

/// 読めない構造は扱わない使い方。
fn placed<const N: usize>(guest: &mut Guest<'_>, at: Va) -> Result<[u8; N], Halt> {
    guest.read::<N>(at).or_fault()?.map_err(|_| Halt::Refused(Kernel32Case::UnreadablePlace.into()))
}

/// `VerifyVersionInfoW(OSVERSIONINFOEXW, 種類の印, 条件の印 (64 ビット))`。
///
/// # 契約
/// - 拒む: OSVERSIONINFOEXW・OSVERSIONINFOEXA の他の大きさ、OSVERSIONINFOEXA でサービスパックを比べる、読めない構造、[`verdict`] の拒むもの
/// - 後: [`verdict`] が成り立てば TRUE で最後のエラーを変えない。成り立たなければ FALSE と ERROR_OLD_WIN_VERSION、種類の印 0 は FALSE と ERROR_BAD_ARGUMENTS (guest/versionmask.golden) @test(sake::guests versionmask::the_default_host_matches_windows)
///
/// # Errors
/// 上の拒むもの。
pub fn verify_version_info_w(mut guest: Guest<'_>, (info, type_mask, low, high): (Va, Flags, Number, Number)) -> Result<Answer, Halt> {
    let [s0, s1, s2, s3, m0, m1, m2, m3, n0, n1, n2, n3, b0, b1, b2, b3, p0, p1, p2, p3] = placed::<20>(&mut guest, info)?;
    let size = u32::from_le_bytes([s0, s1, s2, s3]);
    let [sp_major, sp_minor] = match size {
        OSVERSIONINFOEXW_LEN => {
            let [a0, a1, i0, i1] = placed::<4>(&mut guest, info.wrapping_add(SP_AT))?;
            [u32::from(u16::from_le_bytes([a0, a1])), u32::from(u16::from_le_bytes([i0, i1]))]
        }
        OSVERSIONINFOEXA_LEN if type_mask.0 & (SP_MAJOR | SP_MINOR) == 0 => [0, 0],
        _ => return Err(Halt::Refused(Kernel32Case::UnmeasuredVersionInfoSize.into())),
    };
    let requested = Requested([u32::from_le_bytes([m0, m1, m2, m3]), u32::from_le_bytes([n0, n1, n2, n3]), u32::from_le_bytes([b0, b1, b2, b3]), u32::from_le_bytes([p0, p1, p2, p3]), sp_major, sp_minor]);
    let mask = joined(Halves { low: low.0, high: high.0 });
    Ok(match verdict(type_mask.0, mask, requested).ok_or_else(|| Halt::Refused(Kernel32Case::UnmeasuredVersionComparison.into()))? {
        Verdict::Holds => Answer::new(TRUE),
        Verdict::Older => Answer::fail(WinError::OLD_WIN_VERSION, FALSE),
        Verdict::BadArguments => Answer::fail(WinError::BAD_ARGUMENTS, FALSE),
    })
}
