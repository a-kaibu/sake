//! 写しの旗・位置の進め方・名前の欄の証明。

use super::calls::{Checked, checked};
use super::{Walk, SnapshotKey, contents, step};
use sake_winapi::error::WinError;

/// 写しを作れる旗は TH32CS_SNAPPROCESS と TH32CS_SNAPMODULE の一つか両方に、TH32CS_INHERIT を足してもよいもの。任意の旗。
#[kani::proof]
#[kani::unwind(1)]
fn toolhelp_flags() {
    let flags: u32 = kani::any();
    let lists = flags & 0x7FFF_FFFF;
    let wanted = contents(flags);
    assert_eq!(wanted.is_some(), lists == 2 || lists == 8 || lists == 10);
    if let Some(wanted) = wanted {
        assert_eq!((wanted.processes, wanted.modules), (lists & 2 != 0, lists & 8 != 0));
    }
}

/// 位置は写しの中だけを答え、答えたら一つ進み、終わりで動かない。Process32First は前の位置に依らない。任意の数と位置。
#[kani::proof]
#[kani::unwind(1)]
fn toolhelp_positions() {
    let count: usize = kani::any();
    let next: usize = kani::any();
    let first: bool = kani::any();
    let stepped = step(count, next, if first { Walk::First } else { Walk::Next });
    let at = if first { 0 } else { next };
    match stepped.shown {
        Some(shown) => assert!(shown == at && shown < count && stepped.next == shown + 1),
        None => assert!(at >= count && stepped.next == at),
    }
    if first {
        assert_eq!(stepped, step(count, kani::any(), Walk::First));
    }
}

/// ファイルの名前はパスの終わりの部分で、`\` を含まない。長さ 4 までの任意のパス。
#[kani::proof]
#[kani::unwind(6)]
fn toolhelp_file_name() {
    let bytes: [u8; 4] = kani::any();
    let name = super::file_name(&bytes);
    assert!(bytes.ends_with(name));
    assert!(!name.contains(&b'\\'));
}

/// 単位の欄はいつも長さの 2 倍のバイトで、終わりの単位は 0。
#[kani::proof]
#[kani::unwind(10)]
fn toolhelp_units() {
    let units: [u16; 3] = kani::any();
    let bytes = super::filled_units(&units, 3);
    assert_eq!(bytes.len(), 6);
    assert_eq!(bytes[4..], [0, 0]);
}

/// 読むのは項目の大きさ以上と写しが揃ったときだけで、渡した写しを読む。片方だけの誤りはそのエラー。任意の大きさと鍵。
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
