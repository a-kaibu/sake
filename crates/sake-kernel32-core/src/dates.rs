//! 日付と時刻の文字列の計算 (kernel32 の `GetDateFormat*`・`GetTimeFormat*`・`EnumCalendarInfoA`)。

pub mod calendar;
pub mod calls;
pub mod enumerate;
pub mod flags;
pub mod render;
