//! 一時ファイルの名前の関数の表。処理は [`sake_winfiles::tempnaming`]。

use sake::win::api::{Api, api};
use sake::win::kernel32::tempnaming::temp_naming;
use sake_winfiles::tempnaming::{get_temp_file_name_a, get_temp_file_name_w};

/// 一時ファイルの名前の関数。
pub static APIS: [Api; 2] = [
    api!(Kernel32, "GetTempFileNameA", narrow pure(temp_naming) get_temp_file_name_a),
    api!(Kernel32, "GetTempFileNameW", narrow pure(temp_naming) get_temp_file_name_w),
];
