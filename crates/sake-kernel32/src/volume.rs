//! ドライブの空き・種類・名前と volume の情報の関数 ([`sake_winfiles::volume`]) の表の行。

use sake::win::api::{Api, api};
use sake::win::kernel32::volumes::{
    get_disk_free_space_a, get_disk_free_space_ex_a, get_disk_free_space_ex_w, get_disk_free_space_w, get_drive_type_a, get_drive_type_w, get_logical_drive_strings_a, get_logical_drive_strings_w, get_logical_drives, get_volume_information_a, get_volume_information_w, volumes,
};

/// ドライブと volume の関数。
pub static APIS: [Api; 11] = [
    api!(Kernel32, "GetDiskFreeSpaceA", narrow pure(volumes) get_disk_free_space_a),
    api!(Kernel32, "GetDiskFreeSpaceExA", narrow pure(volumes) get_disk_free_space_ex_a),
    api!(Kernel32, "GetDiskFreeSpaceExW", pure(volumes) get_disk_free_space_ex_w),
    api!(Kernel32, "GetDiskFreeSpaceW", pure(volumes) get_disk_free_space_w),
    api!(Kernel32, "GetLogicalDrives", narrow pure(volumes) get_logical_drives),
    api!(Kernel32, "GetLogicalDriveStringsA", narrow pure(volumes) get_logical_drive_strings_a),
    api!(Kernel32, "GetLogicalDriveStringsW", pure(volumes) get_logical_drive_strings_w),
    api!(Kernel32, "GetDriveTypeA", pure(volumes) get_drive_type_a),
    api!(Kernel32, "GetDriveTypeW", narrow pure(volumes) get_drive_type_w),
    api!(Kernel32, "GetVolumeInformationA", narrow pure(volumes) get_volume_information_a),
    api!(Kernel32, "GetVolumeInformationW", narrow pure(volumes) get_volume_information_w),
];
