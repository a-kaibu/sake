//! 8.3 の名前を調べる関数の表。処理は [`sake_winfiles::path::legal`]。

use sake::win::api::{Api, api};
use sake::win::kernel32::directories::directories;
use sake_winfiles::path::legal::{check_name_legal_a, check_name_legal_w};

/// 8.3 の名前を調べる関数。
pub static APIS: [Api; 2] = [
    api!(Kernel32, "CheckNameLegalDOS8Dot3A", narrow pure(directories) check_name_legal_a),
    api!(Kernel32, "CheckNameLegalDOS8Dot3W", narrow pure(directories) check_name_legal_w),
];
