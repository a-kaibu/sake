//! 日付と時刻の文字列と、暦の情報の列挙の関数の表。処理は [`sake_kernel32_core::dates`]。

use sake::win::api::{Api, api};
use sake::win::kernel32::date_texts::date_texts;
use sake_kernel32_core::dates::calls::{self, named};
use sake_kernel32_core::dates::enumerate::EnumCalendarInfoA;

/// 日付と時刻の文字列の関数。
pub static APIS: [Api; 7] = [
    api!(Kernel32, "EnumCalendarInfoA", narrow step(date_texts) EnumCalendarInfoA),
    api!(Kernel32, "GetDateFormatA", narrow pure(date_texts) calls::get_date_format_a),
    api!(Kernel32, "GetDateFormatEx", pure(date_texts) named::get_date_format_ex),
    api!(Kernel32, "GetTimeFormatEx", pure(date_texts) named::get_time_format_ex),
    api!(Kernel32, "GetDateFormatW", pure(date_texts) calls::get_date_format_w),
    api!(Kernel32, "GetTimeFormatA", narrow pure(date_texts) calls::get_time_format_a),
    api!(Kernel32, "GetTimeFormatW", pure(date_texts) calls::get_time_format_w),
];
