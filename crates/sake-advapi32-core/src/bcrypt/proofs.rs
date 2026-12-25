//! `BCryptGenRandom` の引数の確かめの性質。Windows 実機との照合は guest/bcryptrng.c の縦断試験。

use super::{INVALID_HANDLE, INVALID_PARAMETER, Kind, SUCCESS, random_status};

/// 成功するのは、開いたハンドルか既定の乱数の NULL で、入れ物があり、許す旗だけのとき。
#[kani::proof]
#[kani::unwind(4)]
fn bcrypt_random() {
    let (kind, flags, buffer): (Kind, u32, bool) = (kani::any(), kani::any(), kani::any());
    let status = random_status(kind, flags, buffer);
    let good = buffer && (kind == Kind::Live && flags <= 1 || kind == Kind::Null && (flags == 2 || flags == 3));
    assert_eq!(status == Some(SUCCESS), good);
    assert!(status.is_none_or(|status| [SUCCESS, INVALID_HANDLE, INVALID_PARAMETER].contains(&status)));
    assert_eq!(status.is_none(), kind == Kind::Unknown || kind == Kind::Closed && flags & 2 != 0);
}
