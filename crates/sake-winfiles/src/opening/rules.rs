//! CreateFile の決まり: 開き方と共有の旗、記憶域の失敗の写し、DACL が開くのを断るか。

use sake_advapi32_core::access::Desired;
use sake_advapi32_core::inherit::{ADD_FILE, Above, DELETE_CHILD, LIST, Node, Opened};
use sake_host::{Create, FoldedPath, StorageError};
use sake_kernel32_core::files::open::{CREATE_ALWAYS, CREATE_NEW, GENERIC_READ, GENERIC_WRITE, OPEN_ALWAYS, OPEN_EXISTING, TRUNCATE_EXISTING};
use sake_winapi::error::WinError;

use crate::files::{Files, Share};

/// 他が読むのを許す。
pub const FILE_SHARE_READ: u32 = 0x1;

/// 他が書くのを許す。
pub const FILE_SHARE_WRITE: u32 = 0x2;

/// 他が消すのを許す。
pub const FILE_SHARE_DELETE: u32 = 0x4;

/// 無いデバイスを開いて測った権利 (読み書き・読むだけ・0)。
pub(super) const DEVICE_ACCESS: [u32; 3] = [GENERIC_READ | GENERIC_WRITE, GENERIC_READ, 0];

/// 無いデバイスを開いて測った共有 (読み書き・読み込みだけ)。
pub(super) const DEVICE_SHARES: [u32; 2] = [FILE_SHARE_READ | FILE_SHARE_WRITE, FILE_SHARE_READ];

/// 開き方の指定 (`dwCreationDisposition`) を記憶域の開き方 (作り方と切り詰めるか) にする。5 つの他は `None`。
#[must_use]
pub const fn disposition(value: u32) -> Option<(Create, bool)> {
    match value {
        CREATE_NEW => Some((Create::New, false)),
        CREATE_ALWAYS => Some((Create::IfMissing, true)),
        OPEN_EXISTING => Some((Create::Never, false)),
        OPEN_ALWAYS => Some((Create::IfMissing, false)),
        TRUNCATE_EXISTING => Some((Create::Never, true)),
        _ => None,
    }
}

/// 共有の引数。FILE_SHARE_* の他のビットがあれば `None`。
#[must_use]
pub const fn sharing(bits: u32) -> Option<Share> {
    if bits & !(FILE_SHARE_READ | FILE_SHARE_WRITE | FILE_SHARE_DELETE) != 0 {
        return None;
    }
    Some(Share { read: bits & FILE_SHARE_READ != 0, write: bits & FILE_SHARE_WRITE != 0, delete: bits & FILE_SHARE_DELETE != 0 })
}

/// 開くときの記憶域の失敗の、ゲストのエラー。ゲストの結果にならない失敗は `None`。
#[must_use]
pub const fn open_error(error: StorageError) -> Option<WinError> {
    match error {
        StorageError::NotFound => Some(WinError::FILE_NOT_FOUND),
        StorageError::PathNotFound => Some(WinError::PATH_NOT_FOUND),
        StorageError::AccessDenied | StorageError::IsDirectory => Some(WinError::ACCESS_DENIED),
        StorageError::AlreadyExists => Some(WinError::FILE_EXISTS),
        StorageError::NotEmpty | StorageError::NotDirectory | StorageError::Failed => None,
    }
}

/// DACL が `path` を `opened` のように開くのを断るか。`node` は有る対象の種類で、`None` は作る。
///
/// - 拒む: 判定や受け継ぐ中身を測っていない DACL と、DACL がファイルを足させないフォルダーへ作ることは `None`
/// - 後: CreateFile はいつも SYNCHRONIZE と属性を読む権利を足して求める。属性を読む権利は親を一覧でき、消す権利は親が子を
///   消せれば持つ (guest/namedsec.golden の empty.*・read.*)
#[must_use]
pub fn refuses(files: &Files, elevated: bool, path: &FoldedPath, node: Option<Node>, opened: Opened) -> Option<bool> {
    // ゲストが DACL を置いていないフォルダーと対象は、断らない。
    let of_parent = |right: u32| match path.parent() {
        Some(parent) if files.governed(&parent) => files.security(&parent, Node::Folder).and_then(|record| record.grants(Desired(right), elevated)),
        Some(_) | None => Some(true),
    };
    let Some(node) = node else {
        return of_parent(ADD_FILE)?.then_some(false);
    };
    if !files.governed(path) {
        return Some(false);
    }
    let wanted = opened.wanted(Above { lists: of_parent(LIST)?, deletes: of_parent(DELETE_CHILD)? });
    Some(!files.security(path, node)?.grants(Desired(wanted), elevated)?)
}
