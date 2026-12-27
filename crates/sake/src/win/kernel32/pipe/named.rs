//! 名前付きのパイプを作ることと開くこと (kernel32 の CreateNamedPipeA と、パイプの名前の CreateFileA)。
//!
//! 引数・名前・同じ名前の二つ目以降の答えは Windows 実機 guest/npname.golden、つながりは guest/npstate.golden。

use sake_kernel32_core::pipe::rights::Ways;
use sake_kernel32_core::pipe::link::Stage;
use super::{Family, LinkKey, Pipes, Rights};
use crate::end::End;
use crate::host::FoldedPath;
use crate::win::error::WinError;

/// 待つ時間を決めずに作ったパイプの空きを待つミリ秒。
pub const DEFAULT_PATIENCE: u32 = 50;

impl Pipes {
    /// `name` の名前に、向き `ways` のパイプを作れるか。もうある名前なら、最初のパイプの作り。
    ///
    /// # 契約
    /// - 拒む: 作れる数を使いきっていれば ERROR_PIPE_BUSY、`first` か、向きが最初のパイプと違えば ERROR_ACCESS_DENIED
    /// - 後: 同じ名前のパイプがあればその作り、無ければ `None` @test(sake::guests npname::the_default_host_matches_windows)
    pub fn room_for(&self, name: &FoldedPath, first: bool, ways: Ways) -> Result<Result<Option<Family>, WinError>, End> {
        let Some(family) = self.links.values().find(|pipe| pipe.served && pipe.name.as_ref() == Some(name)).map(|pipe| pipe.family) else { return Ok(Ok(None)) };
        Ok(if self.instances(family)? >= family.most {
            Err(super::PIPE_BUSY)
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
    pub fn free(&self, name: &FoldedPath, rights: Rights) -> Result<LinkKey, WinError> {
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
        free.ok_or(super::PIPE_BUSY)
    }
}

