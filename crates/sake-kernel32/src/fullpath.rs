//! 完全な名前 (kernel32 の `GetFullPathNameA`・`GetFullPathNameW`)。
//!
//! 名前を開かずに、文字だけで畳む (guest/fullname.golden・guest/fullpathw.golden)。
//! - 頭は、`\\サーバー\共有`、`\\?\`・`\\.\`、`X:\`、`\` (現在のドライブ)、`X:` (現在のドライブなら現在のディレクトリ、他は大文字にした
//!   ドライブの根)、他は現在のディレクトリ。`..` は頭より上へ行かない。
//! - 区切りは `\` と `/` で、`\` にして続きを一つにする。
//! - 終わりの部分は点と空白を全て落とし (空になれば区切りで終わる名前)、途中の部分は前が点でない終わりの点を一つだけ落とす。
//! - DOS のデバイスの名前 (終わりの点・空白・コロンを除いて比べる) は `\\.\` を付けただけの名前になる。道筋の中では `NUL` だけがデバイス。
//! - 使えない字 (`*`・`?`) も無いドライブもそのまま。成功は最後のエラーを変えず、空の名前は ERROR_INVALID_NAME で 0。
//!
//! A 版は、名前を UTF-16 にして同じに畳み、既定の ANSI コードページのバイトへ戻す。
//!
//! 処理は [`sake_winfiles::directories`] にある。

use sake::end::End;
use sake::win::api::{Api, api, unsupported};
use sake::win::kernel32::directories::{directories, get_full_path_name_a, get_full_path_name_w};
pub use sake::win::kernel32::directories::{full_name, full_units};
use sake::win::kernel32::path::PathError;
use sake::win::state;

/// 完全な名前の関数。
pub static APIS: [Api; 2] = [
    api!(Kernel32, "GetFullPathNameA", pure(directories) get_full_path_name_a),
    api!(Kernel32, "GetFullPathNameW", pure(directories) get_full_path_name_w),
];

/// 名前を文字かバイトにできなかった `error` で `api` を止める理由。
#[must_use]
pub fn name_error(api: &'static str, error: PathError) -> End {
    match error {
        PathError::Unsupported(case) => unsupported(api, case),
        PathError::Guest(_) => state("名前を畳むだけの関数の、ゲストへ返すエラー"),
    }
}
