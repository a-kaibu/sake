//! タイム ゾーンの関数の行 ([`sake_kernel32_core::zone::calls`])。

use sake::win::api::{Api, Widths, api};
use sake::win::kernel32::zones::{get_dynamic_time_zone_information, get_time_zone_information_for_year, system_time_to_tz_specific_local_time, tz_specific_local_time_to_system_time, zoned};
use sake_kernel32_core::clock::calls::get_system_time_as_file_time;

use crate::clock::clocked;

/// タイム ゾーンの関数。
pub static APIS: [Api; 5] = [
    api!(Kernel32, "GetDynamicTimeZoneInformation", narrow pure(zoned) get_dynamic_time_zone_information),
    Api { widths: Widths::Narrow, ..api!(Kernel32, "GetSystemTimePreciseAsFileTime", pure(clocked) get_system_time_as_file_time) },
    api!(Kernel32, "GetTimeZoneInformationForYear", narrow pure(zoned) get_time_zone_information_for_year),
    api!(Kernel32, "SystemTimeToTzSpecificLocalTime", pure(zoned) system_time_to_tz_specific_local_time),
    api!(Kernel32, "TzSpecificLocalTimeToSystemTime", narrow pure(zoned) tz_specific_local_time_to_system_time),
];
