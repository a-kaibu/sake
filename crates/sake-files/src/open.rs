//! 開いたものへの操作。

mod openable;
mod opening;
mod transfer;
mod writing;
mod position;
mod handles;
mod passing;
mod unnamed;
pub use unnamed::Tmpfile;
pub use self::passing::{Carried, Installed};

use crate::{Answer, Case, Failure, Files, Refusal};
use crate::store::{Store, StoreError};
use crate::table::{Access, Status};

/// 名前が無いときに作るか。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Create {
    /// 作らない。
    No,
    /// 無ければ、この権限で作る。
    Missing(u16),
    /// この権限で作る。在れば断る。
    New(u16),
}

/// 名前の最後がシンボリックリンクなら。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LastLink {
    /// たどる。
    Follow,
    /// 断る。
    Refuse,
    /// リンクそのものを開く。
    Open,
}

/// 開き方。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Open {
    /// 向き。
    pub access: Access,
    /// 状態の旗。
    pub status: Status,
    /// 作るか。
    pub create: Create,
    /// 最後のシンボリックリンク。
    pub link: LastLink,
    /// 内容を捨てる。
    pub truncate: bool,
    /// ディレクトリだけを開く。
    pub directory: bool,
    /// 開いてよいファイルの大きさの上限。無ければどの大きさでも。
    pub largest: Option<u64>,
    /// `exec` で閉じる。
    pub close_on_exec: bool,
    /// OS の層が後で示すために覚える、開いた後は変わらない旗。
    pub kept: u32,
}

/// `lseek` の数え始め。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Whence {
    /// 始まり。
    Start,
    /// 今の位置。
    Current,
    /// 終わり。
    End,
    /// 指した所から後の、最初の隙間。
    Hole,
    /// 指した所から後の、最初の内容。
    Data,
}

/// 置き場所の失敗の、断る理由。
pub(crate) const fn stored(error: StoreError) -> Failure {
    match error {
        StoreError::Full => Failure::Refused(Refusal::NoSpace),
        StoreError::Failed => Failure::Refused(Refusal::Io),
    }
}

/// 開いたものを分け合う先の、決めた番号。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Onto(pub i32);

/// ファイルの中の、呼び出しの渡した範囲 (負かもしれない)。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Part {
    /// 始まりの位置。
    pub offset: i64,
    /// 長さ。
    pub length: i64,
}

/// fallocate(2) の旗。
const KEEP_SIZE: u32 = 1;
const PUNCH_HOLE: u32 = 2;
const COLLAPSE_RANGE: u32 = 8;
const ZERO_RANGE: u32 = 0x10;
const INSERT_RANGE: u32 = 0x20;
const UNSHARE_RANGE: u32 = 0x40;

/// tmpfs のできる fallocate(2)。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Allocation {
    /// 塊を取っておく。`grow` なら長さも伸ばす。
    Reserve { grow: bool },
    /// 穴を空ける。
    Punch,
}

impl Allocation {
    /// どのファイルシステムにも頼めない組を断る (vfs_fallocate)。
    const fn known(mode: u32) -> Result<(), Refusal> {
        let collapses = mode & COLLAPSE_RANGE != 0 && mode != COLLAPSE_RANGE;
        let inserts = mode & INSERT_RANGE != 0 && mode != INSERT_RANGE;
        let unshares = mode & UNSHARE_RANGE != 0 && mode & !(UNSHARE_RANGE | KEEP_SIZE) != 0;
        if mode & !(KEEP_SIZE | PUNCH_HOLE | COLLAPSE_RANGE | ZERO_RANGE | INSERT_RANGE | UNSHARE_RANGE) != 0
            || mode & (PUNCH_HOLE | ZERO_RANGE) == PUNCH_HOLE | ZERO_RANGE
            || mode & PUNCH_HOLE != 0 && mode & KEEP_SIZE == 0
        {
            Err(Refusal::NotSupported)
        } else if collapses || inserts || unshares {
            Err(Refusal::Invalid)
        } else {
            Ok(())
        }
    }

    /// tmpfs にできるのは、取っておくことと穴を空けることだけ (shmem_fallocate)。
    const fn of(mode: u32) -> Result<Allocation, Refusal> {
        match mode {
            0 => Ok(Allocation::Reserve { grow: true }),
            KEEP_SIZE => Ok(Allocation::Reserve { grow: false }),
            mode if mode == PUNCH_HOLE | KEEP_SIZE => Ok(Allocation::Punch),
            _ => Err(Refusal::NotSupported),
        }
    }
}

/// 位置を置き場所の番地にする。
pub(crate) fn place(offset: i64) -> Answer<u64> {
    u64::try_from(offset).map_err(|_| Refusal::Invalid.into())
}

/// `from` から `len` バイト進んだ位置。
fn after(from: i64, len: usize) -> Answer<i64> {
    i64::try_from(len).ok().and_then(|len| from.checked_add(len)).ok_or(Failure::Unmeasured(Case::FarWrite))
}

/// `lseek` の行き先。`hole` は最初の隙間の位置 (内容の終わり)、内容も隙間も無いものなら `None`。
///
/// # 契約
/// - 拒む: 位置が表せなければ `Refusal::Overflow`、負になれば `Refusal::Invalid`、探す所に無ければ `Refusal::NothingThere`
/// - 後: 0 以上の位置 @kani(a_sought_place_is_never_negative)
pub(crate) fn sought(from: i64, size: i64, hole: Option<i64>, offset: i64, whence: Whence) -> Result<i64, Refusal> {
    let found = hole.filter(|hole| (0..*hole).contains(&offset)).ok_or(Refusal::NothingThere);
    let to = match whence {
        Whence::Start => offset,
        Whence::Current => from.checked_add(offset).ok_or(Refusal::Overflow)?,
        Whence::End => size.checked_add(offset).ok_or(Refusal::Overflow)?,
        Whence::Hole => found?,
        Whence::Data => found.map(|_| offset)?,
    };
    if to < 0 { Err(Refusal::Invalid) } else { Ok(to) }
}

/// `/proc/<番号>/fd` のリンクの `stat` の大きさ (Linux)。
const DESCRIPTOR_LINK: u64 = 64;

impl<S: Store> Files<S> {
}
