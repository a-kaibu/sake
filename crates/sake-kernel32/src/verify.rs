//! OS の版の比べ (kernel32 の `VerSetConditionMask`・`VerifyVersionInfoW`)。
//!
//! Windows 実機 (guest/versionmask.golden、808) で測った規則:
//!
//! - VerSetConditionMask は種類の印の一番上のビット (0 から 8) の番号の 3 倍の場所に、条件の下の 3 ビットを前の値へ OR で
//!   足し、最上位のビット (63) を立てる。種類の印が 0 なら前の値のまま。最後のエラーは変えない。
//! - VerifyVersionInfoW は、互換の宣言の無い実行ファイルに見せる版 6.2.9200 (GetVersionExA と同じ、[`sake::win::kernel32::version`]) と
//!   比べる。成り立てば TRUE で最後のエラーを変えず、成り立たなければ FALSE と ERROR_OLD_WIN_VERSION。種類の印が 0 なら
//!   FALSE と ERROR_BAD_ARGUMENTS。比べる欄の条件が 0 なら比べない (TRUE)。major・minor・サービスパックの major・minor の
//!   どれかの組を全部「以上」で比べるときは、選んだ欄をこの順の辞書の順で比べる (6.1 SP9.9 は 6.2 SP0.0 以下)。

use sake::end::End;
use sake::guest::Va;
use sake::win::Reply;
use sake::win::abi::{self, Guest};
use sake::win::api::{Api, FALSE, TRUE, api, unsupported};
use sake::win::args::{Flags, Number};
use sake::win::cases::Kernel32Case;
use sake::win::ctx::Ctx;
use sake::win::error::WinError;
use sake::win::kernel32::Kernel32;
use sake_kernel32_core::version::{Halves, Requested, SP_MAJOR, SP_MINOR, Verdict, condition_mask, joined, verdict};

/// OSVERSIONINFOEXW の大きさ。
const OSVERSIONINFOEXW_LEN: u32 = 284;
/// OSVERSIONINFOEXA の大きさ (VerifyVersionInfoW も受け取る。guest/versionmask.golden の size156)。
const OSVERSIONINFOEXA_LEN: u32 = 156;
/// OSVERSIONINFOEXW の wServicePackMajor の場所 (wServicePackMinor が続く)。
const SP_AT: u32 = 276;

/// OS の版の比べの関数。
pub static APIS: [Api; 2] = [
    api!(Kernel32, "VerSetConditionMask", ver_set_condition_mask),
    api!(Kernel32, "VerifyVersionInfoW", verify_version_info_w),
];

/// `VerSetConditionMask(条件の印 (64 ビット), 種類の印, 条件)`。
///
/// # 契約
/// - 拒む: [`condition_mask`] の拒むものは `Unsupported`
/// - 後: [`condition_mask`] の値を EDX:EAX で返し、最後のエラーを変えない @test(sake::guests versionmask::the_default_host_matches_windows)
/// - 変える: なし
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, (Number, Number, Flags, Flags)) -> Result<Reply, End>)]
fn ver_set_condition_mask(_: &mut Ctx<'_, '_, Kernel32>, (low, high, type_mask, condition): (Number, Number, Flags, Flags)) -> Result<Reply, End> {
    // 条件は BYTE の引数 (積んだ 4 バイトの下の 1 バイト)。
    let [condition, ..] = condition.0.to_le_bytes();
    let mask = joined(Halves { low: low.0, high: high.0 });
    condition_mask(mask, type_mask.0, condition).map(Reply::Return64).ok_or(unsupported("VerSetConditionMask", Kernel32Case::UnmeasuredVersionType))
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
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, (Va, Flags, Number, Number)) -> Result<Reply, End>)]
fn verify_version_info_w(ctx: &mut Ctx<'_, '_, Kernel32>, (info, type_mask, low, high): (Va, Flags, Number, Number)) -> Result<Reply, End> {
    const API: &str = "VerifyVersionInfoW";
    let mut head = [0u8; 20];
    abi::read_into(ctx.process(), ctx.env(), info, &mut head).or_unsupported(API, Kernel32Case::UnreadablePlace)?;
    let [s0, s1, s2, s3, m0, m1, m2, m3, n0, n1, n2, n3, b0, b1, b2, b3, p0, p1, p2, p3] = head;
    let size = u32::from_le_bytes([s0, s1, s2, s3]);
    let [sp_major, sp_minor] = match size {
        OSVERSIONINFOEXW_LEN => {
            let mut bytes = [0u8; 4];
            abi::read_into(ctx.process(), ctx.env(), info.wrapping_add(SP_AT), &mut bytes).or_unsupported(API, Kernel32Case::UnreadablePlace)?;
            let [a0, a1, i0, i1] = bytes;
            [u32::from(u16::from_le_bytes([a0, a1])), u32::from(u16::from_le_bytes([i0, i1]))]
        }
        OSVERSIONINFOEXA_LEN if type_mask.0 & (SP_MAJOR | SP_MINOR) == 0 => [0, 0],
        _ => return Err(unsupported(API, Kernel32Case::UnmeasuredVersionInfoSize)),
    };
    let requested = Requested([u32::from_le_bytes([m0, m1, m2, m3]), u32::from_le_bytes([n0, n1, n2, n3]), u32::from_le_bytes([b0, b1, b2, b3]), u32::from_le_bytes([p0, p1, p2, p3]), sp_major, sp_minor]);
    let mask = joined(Halves { low: low.0, high: high.0 });
    match verdict(type_mask.0, mask, requested).ok_or(unsupported(API, Kernel32Case::UnmeasuredVersionComparison))? {
        Verdict::Holds => Ok(Reply::Return(TRUE)),
        Verdict::Older => ctx.fail(WinError::OLD_WIN_VERSION, FALSE),
        Verdict::BadArguments => ctx.fail(WinError::BAD_ARGUMENTS, FALSE),
    }
}
