//! OS の版の比べ (kernel32 の `VerSetConditionMask`・`VerifyVersionInfoA`・`W`)。
//!
//! Windows 実機 (guest/versionmask.golden、808) で測った規則:
//!
//! - VerSetConditionMask は種類の印の一番上のビット (0 から 8) の番号の 3 倍の場所に、条件の下の 3 ビットを前の値へ OR で
//!   足し、最上位のビット (63) を立てる。種類の印が 0 なら前の値のまま。最後のエラーは変えない。
//! - VerifyVersionInfoW は、互換の宣言の無い実行ファイルに見せる版 6.2.9200 (GetVersionExA と同じ、[`sake::win::kernel32::version`]) と
//!   比べる。成り立てば TRUE で最後のエラーを変えず、成り立たなければ FALSE と ERROR_OLD_WIN_VERSION。種類の印が 0 なら
//!   FALSE と ERROR_BAD_ARGUMENTS。比べる欄の条件が 0 なら比べない (TRUE)。major・minor・サービスパックの major・minor の
//!   どれかの組を全部「以上」で比べるときは、選んだ欄をこの順の辞書の順で比べる (6.1 SP9.9 は 6.2 SP0.0 以下)。
//!
//! 処理は [`sake_kernel32_core::version::verify`] にある。

use sake::win::api::{Api, api};
use sake_kernel32_core::version::verify::{ver_set_condition_mask, verify_version_info_a, verify_version_info_w};

use crate::memory_of as memory;

/// OS の版の比べの関数。
pub static APIS: [Api; 3] = [
    api!(Kernel32, "VerSetConditionMask", narrow pure(memory) ver_set_condition_mask),
    api!(Kernel32, "VerifyVersionInfoA", narrow pure(memory) verify_version_info_a),
    api!(Kernel32, "VerifyVersionInfoW", narrow pure(memory) verify_version_info_w),
];
