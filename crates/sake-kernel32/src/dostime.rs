//! FILETIME と DOS の日時・暦の時刻の変換の関数の表。処理は [`sake_kernel32_core::files::dostime::calls`]。

use sake::win::api::{Api, api};
use sake_kernel32_core::files::dostime::calls::{dos_date_time_to_file_time, file_time_to_dos_date_time, system_time_to_file_time};

use crate::memory_of as memory;

/// DOS の日時の関数。
pub static APIS: [Api; 3] = [
    api!(Kernel32, "FileTimeToDosDateTime", pure(memory) file_time_to_dos_date_time),
    api!(Kernel32, "DosDateTimeToFileTime", pure(memory) dos_date_time_to_file_time),
    api!(Kernel32, "SystemTimeToFileTime", pure(memory) system_time_to_file_time),
];
