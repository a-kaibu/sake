//! 文字列の写し (`SHStrDupA`・`SHStrDupW`) と、プロセスの間で渡すブロックの表。処理は `sake_shlwapi_core::blocks::calls` にある。

use sake::win::api::{Api, api};
use sake_shlwapi_core::blocks::calls::{AllocShared, FreeShared, Narrow, StrDup, Wide, sh_lock_shared, sh_unlock_shared};

use super::needs;

/// 写しとブロックの関数。
pub static APIS: [Api; 6] = [
    api!(Shlwapi, "SHAllocShared", step(needs::sharing) AllocShared),
    api!(Shlwapi, "SHFreeShared", step(needs::sharing) FreeShared),
    api!(Shlwapi, "SHLockShared", pure(needs::sharing) sh_lock_shared),
    api!(Shlwapi, "SHStrDupA", step(needs::texts) StrDup<Narrow>),
    api!(Shlwapi, "SHStrDupW", step(needs::texts) StrDup<Wide>),
    api!(Shlwapi, "SHUnlockShared", pure(needs::sharing) sh_unlock_shared),
];
