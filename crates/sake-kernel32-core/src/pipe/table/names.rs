//! 名前のパイプ: 同じ名前の作り、空き、空きを待つスレッド。

use kome::{ObjectId, ProcessId, ThreadId};
use sake_core::end::Broken;
use sake_ordered::BTreeMap;
use sake_save::Save;

use crate::error::WinError;

use super::super::codes::PIPE_BUSY;
use super::super::link::Stage;
use super::super::rights::{Rights, Ways};
use super::super::vacancy::{Vacancy, judged};
use super::Pipes;
use super::types::{Family, LinkKey};

impl<N> Default for Waiters<N> {
    fn default() -> Self {
        Self { asleep: BTreeMap::new(), told: BTreeMap::new() }
    }
}

/// 空きを待つスレッドと、起こしたスレッドの答え (システム全体)。
#[derive(Debug, Save)]
pub struct Waiters<N> {
    /// 待っているスレッド。
    pub asleep: BTreeMap<ThreadId, Waiter<N>>,
    /// 起こしたスレッドが受け取る答え (空いたら `Ok`)。
    pub told: BTreeMap<ThreadId, Result<(), WinError>>,
}

/// 名前の空きを待つスレッド。
#[derive(Debug, Save)]
pub struct Waiter<N> {
    /// 待つプロセス。
    pub process: ProcessId,
    /// 空きを知らせる合図。
    pub signal: ObjectId,
    /// 待つパイプの名前。
    pub name: N,
}

impl<N> Waiters<N> {
    /// 待っているスレッドが無いか。
    ///
    /// # 契約
    /// - 後: 待っているスレッドが無いか @test(sake::guests npopen::the_default_host_matches_windows)
    #[must_use]
    pub const fn is_empty(&self) -> bool {
        self.asleep.is_empty()
    }

    /// 終わったスレッドの待ちと答えを捨てる。
    ///
    /// # 契約
    /// - 後: `thread` の待ちも答えも残らない @test(sake::guests npopen::the_default_host_matches_windows)
    pub fn forget(&mut self, thread: ThreadId) {
        self.asleep.remove(&thread);
        self.told.remove(&thread);
    }
}


impl<N: PartialEq> Pipes<N> {
    /// `name` の名前の空き。
    ///
    /// # 契約
    /// - 拒む: 空きが無ければ `None`
    /// - 後: 相手を待っているパイプがあれば `Ok`、サーバーの端の開いているパイプが無ければ ERROR_FILE_NOT_FOUND @test(sake::guests npopen::the_default_host_matches_windows)
    #[must_use]
    pub fn vacancy(&self, name: &N) -> Option<Result<(), WinError>> {
        judged(self.links.values().map(|pipe| (pipe.served && pipe.name.as_ref() == Some(name)).then(|| pipe.link.stage()))).map(|vacancy| match vacancy {
            Vacancy::Free => Ok(()),
            Vacancy::Missing => Err(WinError::FILE_NOT_FOUND),
        })
    }

    /// `name` の最初のパイプの決めた、空きを待つミリ秒。
    ///
    /// # 契約
    /// - 拒む: サーバーの端の開いているパイプが無ければ `None`
    /// - 後: 最初に作ったときの時間 @test(sake::guests npopen::the_default_host_matches_windows)
    #[flux_rs::spec(fn(&Pipes, &N) -> Option<u32>)]
    #[must_use]
    pub fn patience(&self, name: &N) -> Option<u32> {
        self.links.values().find(|pipe| pipe.served && pipe.name.as_ref() == Some(name)).map(|pipe| pipe.family.patience)
    }

    /// `name` の名前に、向き `ways` のパイプを作れるか。もうある名前なら、最初のパイプの作り。
    ///
    /// # 契約
    /// - 拒む: 作れる数を使いきっていれば ERROR_PIPE_BUSY、`first` か、向きが最初のパイプと違えば ERROR_ACCESS_DENIED
    /// - 後: 同じ名前のパイプがあればその作り、無ければ `None` @test(sake::guests npname::the_default_host_matches_windows)
    pub fn room_for(&self, name: &N, first: bool, ways: Ways) -> Result<Result<Option<Family>, WinError>, Broken> {
        let Some(family) = self.links.values().find(|pipe| pipe.served && pipe.name.as_ref() == Some(name)).map(|pipe| pipe.family) else { return Ok(Ok(None)) };
        Ok(if self.instances(family)? >= family.most {
            Err(PIPE_BUSY)
        } else if first || (family.inward, family.outward) != (ways.inward, ways.outward) {
            Err(WinError::ACCESS_DENIED)
        } else {
            Ok(Some(family))
        })
    }

    /// `name` の名前の、権利 `rights` でつなげる、相手を待っている最初のパイプ。
    ///
    /// # 契約
    /// - 拒む: 名前が無ければ ERROR_FILE_NOT_FOUND、流れない向きの権利を求めれば ERROR_ACCESS_DENIED、待っているパイプが無ければ ERROR_PIPE_BUSY
    /// - 後: 待っているもののうち最初に作ったもの @test(sake::guests npstate::the_default_host_matches_windows) @test(sake::guests npname::the_default_host_matches_windows)
    pub fn free(&self, name: &N, rights: Rights) -> Result<LinkKey, WinError> {
        let mut family = None;
        let mut free = None;
        for (key, pipe) in &self.links {
            if pipe.served && pipe.name.as_ref() == Some(name) {
                family = family.or(Some(pipe.family));
                if pipe.link.stage() == Stage::Listening {
                    free = free.or(Some(*key));
                }
            }
        }
        let Some(family) = family else { return Err(WinError::FILE_NOT_FOUND) };
        if rights.has(Rights::READ) && !family.outward || rights.has(Rights::WRITE) && !family.inward {
            return Err(WinError::ACCESS_DENIED);
        }
        free.ok_or(PIPE_BUSY)
    }
}
