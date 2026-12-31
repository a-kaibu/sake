//! 日付と時刻の文字列の関数の表。処理は [`sake_kernel32_core::dates::calls`]。

use sake::win::api::{Api, api};
use sake::win::kernel32::date_texts::date_texts;
use sake_kernel32_core::dates::calls;

/// 日付と時刻の文字列の関数。
pub static APIS: [Api; 4] = [
    api!(Kernel32, "GetDateFormatA", narrow pure(date_texts) calls::get_date_format_a),
    api!(Kernel32, "GetDateFormatW", pure(date_texts) calls::get_date_format_w),
    api!(Kernel32, "GetTimeFormatA", narrow pure(date_texts) calls::get_time_format_a),
    api!(Kernel32, "GetTimeFormatW", pure(date_texts) calls::get_time_format_w),
];
