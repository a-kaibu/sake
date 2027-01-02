//! スレッドの利用者とグループを替える (`setuid`・`setgid`)。

use sake_linux_core::userns::{Global, Ids};

use super::Thread;
use crate::calls::widen;
use crate::mman::Failure;
use crate::end::Case;
use crate::errno::Errno;

/// 使う人の番号を替えるときの、新しい番号。`wanted` は呼んだプロセスの名前空間の番号で、`ids` が始めの番号にする。
///
/// # 契約
/// - 拒む: 対応の無い番号 (-1 を含む) なら EINVAL、特権が無く、今と違う番号なら EPERM
/// - 後: `wanted` の指す始めの番号 @test(sake-linux thread::tests::only_the_superuser_changes_identity)
const fn changed(now: Global, wanted: u32, ids: Ids, privileged: bool) -> Result<Global, Errno> {
    let Some(wanted) = ids.global(wanted) else { return Err(Errno::Invalid) };
    if privileged || now.number() == wanted.number() {
        Ok(wanted)
    } else {
        Err(Errno::NotPermitted)
    }
}

/// 識別の番号の幅。16 ビットの古い呼び出しは、溢れた番号を別の番号にする。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum IdWidth {
    /// 16 ビット。
    Short,
    /// 32 ビット。
    Full,
}

impl IdWidth {
    /// 引数の番号。16 ビットの -1 は 32 ビットの -1。
    pub(crate) const fn wanted(self, argument: u32) -> u32 {
        match self {
            IdWidth::Short => widen(argument),
            IdWidth::Full => argument,
        }
    }
}

/// setfsuid(2)・setfsgid(2) の頼みを確かめる。`now` は今の利用者かグループの番号。
///
/// ファイルを扱う番号はいつも利用者 (グループ) の番号と同じなので、特権の無い呼び出しは、どの番号を頼んでも替えない
/// (許されるのは今の番号だけで、他は黙って断る)。
///
/// # 契約
/// - 拒む: 特権があり、対応のある別の番号なら、ファイルを扱う番号だけが違う形になる
/// - 後: 何も替えない @test(sake-linux thread::tests::only_the_superuser_changes_identity) @test(runtime_calls_match_linux)
pub(crate) const fn file_owner(now: Global, wanted: Option<Global>, privileged: bool) -> Result<(), Failure> {
    match wanted {
        Some(wanted) if privileged && wanted.number() != now.number() => Err(Failure::Unsupported(Case::FileIdentity)),
        _ => Ok(()),
    }
}

impl Thread {
    /// setuid(2)。実・実効・保存のユーザーはいつも同じ。
    ///
    /// # 契約
    /// - 拒む: 対応の無い番号なら EINVAL、特権が無く、今と違う番号なら EPERM
    /// - 後: ユーザーは `user` @test(sake-linux thread::tests::only_the_superuser_changes_identity) @test(runtime_calls_match_linux)
    #[flux_rs::spec(fn(&mut Self, u32, Ids, bool) -> Result<u64, Errno>)]
    pub(crate) fn set_user(&mut self, user: u32, ids: Ids, capable: bool) -> Result<u64, Errno> {
        let changed = changed(self.user, user, ids, capable || self.user.number() == 0)?;
        self.dumpable &= changed == self.user;
        self.user = changed;
        Ok(0)
    }

    /// setgid(2)。実・実効・保存のグループはいつも同じ。
    ///
    /// # 契約
    /// - 拒む: 番号が -1 なら EINVAL、特権が無く、今と違う番号なら EPERM
    /// - 後: グループは `group` @test(sake-linux thread::tests::only_the_superuser_changes_identity) @test(runtime_calls_match_linux)
    #[flux_rs::spec(fn(&mut Self, u32, Ids, bool) -> Result<u64, Errno>)]
    pub(crate) fn set_group(&mut self, group: u32, ids: Ids, capable: bool) -> Result<u64, Errno> {
        let changed = changed(self.group, group, ids, capable || self.user.number() == 0)?;
        self.dumpable &= changed == self.group;
        self.group = changed;
        Ok(0)
    }
}

/// 利用者を替えた時の、プロセスの数の上限との関係。超えた利用者に替わったスレッドは、超えている間は実行するファイルを入れ替えられない。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum Crowding {
    /// 超えていない。
    #[default]
    Within,
    /// 替わった時に超えていた。`over` は今も超えているか。
    Flagged {
        /// 今の呼び出しの時点で超えているか。
        over: bool,
    },
}
