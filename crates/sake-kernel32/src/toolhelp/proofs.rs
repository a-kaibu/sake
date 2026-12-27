//! プロセスの一覧の写しの、大きさとハンドルの確かめの証明。

use super::{Checked, SnapshotKey, checked};
use sake::win::error::WinError;

/// 読むのは 296 以上の大きさと写しが揃ったときだけで、渡した写しを読む。片方だけの誤りはそのエラー。任意の大きさと鍵。
#[kani::proof]
#[kani::unwind(1)]
fn toolhelp_entry_checks() {
    let size: u32 = kani::any();
    let key = if kani::any() { Some(SnapshotKey::proof(kani::any())) } else { None };
    match checked(size, 296, WinError::BAD_LENGTH, key) {
        Checked::Read(read) => assert!(size >= 296 && key == Some(read)),
        Checked::Fail(error) => {
            assert!((size < 296) != key.is_none());
            assert_eq!(error, if size < 296 { WinError::BAD_LENGTH } else { WinError::INVALID_HANDLE });
        }
        Checked::Unmeasured => assert!(size < 296 && key.is_none()),
    }
}

