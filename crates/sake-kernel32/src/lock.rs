//! ファイルの範囲の錠と書き出し (kernel32 の LockFile・UnlockFile・LockFileEx・UnlockFileEx・FlushFileBuffers) の表の行。処理は
//! [`sake_winfiles::locking`] にある。

use sake::win::api::{Api, api};
use sake::win::kernel32::lockex::{flushing, locking};
use sake_winfiles::locking::flush::FlushFileBuffers;
use sake_winfiles::locking::{LockFileEx, lock_file, unlock_file, unlock_file_ex};

/// 関数の表。
pub static APIS: [Api; 5] = [
    api!(Kernel32, "LockFile", narrow pure(locking) lock_file),
    api!(Kernel32, "UnlockFile", narrow pure(locking) unlock_file),
    api!(Kernel32, "FlushFileBuffers", step(flushing) FlushFileBuffers),
    api!(Kernel32, "LockFileEx", step(locking) LockFileEx),
    api!(Kernel32, "UnlockFileEx", pure(locking) unlock_file_ex),
];
