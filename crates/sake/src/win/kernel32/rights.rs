//! 待ち合わせのオブジェクト (イベント・セマフォ・mutex・待機可能タイマ) のハンドルの権利。
//!
//! Windows 実機 (guest/syncex.golden) で測った規則:
//! - 新しく作るときは、どの権利を求めても作れ、ハンドルは種類の全ての権利との共通部分だけを持つ。
//! - 在るものを開くか作り直すときは、写した権利が空か種類の外なら ERROR_ACCESS_DENIED。
//! - 監査の権利 (ACCESS_SYSTEM_SECURITY) は ERROR_PRIVILEGE_NOT_HELD。名前を渡して作るときは名前の誤りと種類の違いより先に、開くときは種類の
//!   違いより後に断る。
//! - まとめた権利 (GENERIC_*) は種類ごとの権利に写し、MAXIMUM_ALLOWED は全ての権利になる。

use sake_save::Save;
use crate::win::args::AccessMask;
use crate::win::error::WinError;

/// 待ち合わせのオブジェクトの種類。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[cfg_attr(kani, derive(kani::Arbitrary))]
pub(in crate::win) enum Kind {
    /// イベント。
    Event,
    /// セマフォ。
    Semaphore,
    /// mutex。
    Mutex,
    /// 待機可能タイマ。
    Timer,
}

/// 待つ権利 (SYNCHRONIZE)。
const SYNCHRONIZE: u32 = 0x0010_0000;
/// 状態を変える権利 (EVENT_MODIFY_STATE・SEMAPHORE_MODIFY_STATE・TIMER_MODIFY_STATE)。
const MODIFY_STATE: u32 = 0x2;
/// ACCESS_SYSTEM_SECURITY (監査の一覧に触れる権利)。
const SYSTEM_SECURITY: u32 = 0x0100_0000;
/// MAXIMUM_ALLOWED。
const MAXIMUM_ALLOWED: u32 = 0x0200_0000;
/// GENERIC_ALL。
const GENERIC_ALL: u32 = 0x1000_0000;
/// GENERIC_EXECUTE。
const GENERIC_EXECUTE: u32 = 0x2000_0000;
/// GENERIC_WRITE。
const GENERIC_WRITE: u32 = 0x4000_0000;
/// GENERIC_READ。
const GENERIC_READ: u32 = 0x8000_0000;
/// 種類ごとの権利に写す、まとめた権利。
const MAPPED: u32 = MAXIMUM_ALLOWED | GENERIC_ALL | GENERIC_EXECUTE | GENERIC_WRITE | GENERIC_READ;

impl Kind {
    /// 種類の全ての権利 (`*_ALL_ACCESS`)。
    ///
    /// # 契約
    /// - 後: mutex は 0x1F0001、他は 0x1F0003 @kani(sync_rights_created) @test(sake::guests syncex::the_default_host_matches_windows)
    #[flux_rs::sig(fn(Self) -> u32{v: v == 0x1F0001 || v == 0x1F0003})]
    pub(super) const fn all(self) -> u32 {
        match self {
            Kind::Mutex => 0x001F_0001,
            Kind::Event | Kind::Semaphore | Kind::Timer => 0x001F_0003,
        }
    }

    /// 求めた権利 `asked` のまとめた権利を、種類の権利に写したもの。
    ///
    /// # 契約
    /// - 後: まとめた権利のビットは消え、GENERIC_READ は問う、GENERIC_WRITE は変える、GENERIC_EXECUTE は待つ権利、GENERIC_ALL と MAXIMUM_ALLOWED は全ての権利になる。他のビットは残る @kani(sync_rights_created) @test(sake::guests syncex::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 権利はゲストの値で、u32 の全ての値をとる
    const fn mapped(self, asked: u32) -> u32 {
        let mut rights = asked & !MAPPED;
        if asked & (GENERIC_ALL | MAXIMUM_ALLOWED) != 0 {
            rights |= self.all();
        }
        if asked & GENERIC_READ != 0 {
            rights |= 0x0002_0001;
        }
        if asked & GENERIC_WRITE != 0 {
            rights |= match self {
                Kind::Mutex => 0x0002_0000,
                Kind::Event | Kind::Semaphore | Kind::Timer => 0x0002_0002,
            };
        }
        if asked & GENERIC_EXECUTE != 0 {
            rights |= 0x0012_0000;
        }
        rights
    }
}

/// 待ち合わせのオブジェクトのハンドルが持つ権利。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
#[save(transparent)]
pub struct Rights(u32);

impl Rights {
    /// 作る関数で、名前を渡したか (`given`) に応じて監査の権利を求めてよいか。
    ///
    /// # 契約
    /// - 拒む: 名前を渡して監査の権利を求めれば ERROR_PRIVILEGE_NOT_HELD
    /// - 後: 他は `()` (名前を渡さなければ断らず、その権利を持たないハンドルになる) @kani(sync_rights_created) @test(sake::guests syncex::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 権利はゲストの値で、u32 の全ての値をとる
    pub(super) const fn auditable(asked: AccessMask, given: bool) -> Result<(), WinError> {
        if given && asked.0 & SYSTEM_SECURITY != 0 { Err(WinError::PRIVILEGE_NOT_HELD) } else { Ok(()) }
    }

    /// 権利 `asked` を求めて種類 `kind` のものを新しく作ったハンドルの権利。
    ///
    /// # 契約
    /// - 後: 写した権利と種類の全ての権利の共通部分 (空でもよい) @kani(sync_rights_created) @test(sake::guests syncex::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 権利はゲストの値で、u32 の全ての値をとる
    pub(super) const fn created(kind: Kind, asked: AccessMask) -> Rights {
        Rights(kind.mapped(asked.0) & kind.all())
    }

    /// 権利 `asked` を求めて、種類 `kind` のものとして在る種類 `found` (写像なら None) のものを開いたハンドルの権利。
    ///
    /// # 契約
    /// - 拒む: 別の種類は ERROR_INVALID_HANDLE、監査の権利は (種類の違いより後に) ERROR_PRIVILEGE_NOT_HELD、写した権利が空か種類の外のビットがあれば ERROR_ACCESS_DENIED
    /// - 後: 写した権利 (空でなく、種類の全ての権利の中) @kani(sync_rights_opened) @test(sake::guests syncex::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 権利はゲストの値で、u32 の全ての値をとる
    pub(super) fn opened(kind: Kind, found: Option<Kind>, asked: AccessMask) -> Result<Rights, WinError> {
        if found != Some(kind) {
            return Err(WinError::INVALID_HANDLE);
        }
        if asked.0 & SYSTEM_SECURITY != 0 {
            return Err(WinError::PRIVILEGE_NOT_HELD);
        }
        let rights = kind.mapped(asked.0);
        if rights == 0 || rights & !kind.all() != 0 { Err(WinError::ACCESS_DENIED) } else { Ok(Rights(rights)) }
    }

    /// 待つ権利。
    ///
    /// # 契約
    /// - 拒む: SYNCHRONIZE が無ければ ERROR_ACCESS_DENIED
    /// - 後: あれば `()` @kani(sync_rights_opened) @test(sake::guests syncex::the_default_host_matches_windows)
    pub(super) const fn waits(self) -> Result<(), WinError> {
        if self.0 & SYNCHRONIZE == 0 { Err(WinError::ACCESS_DENIED) } else { Ok(()) }
    }

    /// 状態を変える権利。
    ///
    /// # 契約
    /// - 拒む: 変える権利が無ければ ERROR_ACCESS_DENIED
    /// - 後: あれば `()` @kani(sync_rights_opened) @test(sake::guests syncex::the_default_host_matches_windows)
    pub(super) const fn changes(self) -> Result<(), WinError> {
        if self.0 & MODIFY_STATE == 0 { Err(WinError::ACCESS_DENIED) } else { Ok(()) }
    }
}

#[cfg(kani)]
mod proofs;
