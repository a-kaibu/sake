//! 錠付きの共有の資源: IDXGIKeyedMutex と、錠を持たない資源への命令の扱い。
//!
//! 実機 (guest/d3d11keyed.golden・d3d11keyeddraw.golden・d3d11keyedbind.golden): 錠の持ち主は資源の物一つ (開き直した物は別)。
//! 持たない資源は深さのほかの口に結べず、写す・消す・更新する・段を作る・解く命令は何もしない。返すと口から外れる。持ち主が
//! 消えても錠は空かない。

use kome::ThreadId;
use sake::end::End;
use sake::win::api::unsupported;
use sake_d3d11_core::lives::Id;

use super::cases::D3d11Case;
use super::command::Command;
use crate::dxgi::Dxgi;
use sake_d3d11_core::pipeline::{Pipeline, Slot};

impl Dxgi {
    /// 番号 `id` が錠付きの資源か。
    pub(crate) fn keyed(&self, id: Id) -> bool {
        sake_d3d11_core::object::shaping::keyed(&self.objects, id)
    }

    /// 番号 `id` が、錠を持っていない錠付きの資源か。
    pub(crate) fn locked_out(&self, id: Id) -> bool {
        self.keyed(id) && !self.root(id).is_ok_and(|root| self.mutexes.get(&root).is_some_and(|mutex| mutex.holds(id)))
    }

    /// 番号 `id` が、錠を持たない資源の見え方か。
    pub(super) fn view_locked_out(&self, id: Id) -> bool {
        self.view_of(id).is_some_and(|view| self.locked_out(view.resource))
    }

    /// 待ったまま終わったスレッドを、錠を待つ者から除く。
    pub(super) fn forget_acquiring(&mut self, thread: ThreadId) {
        if let Some(acquiring) = self.acquiring.remove(&thread)
            && let Ok(root) = self.root(acquiring.resource)
            && let Some(mutex) = self.mutexes.get_mut(&root)
        {
            mutex.forget(thread);
        }
    }
}

/// パイプラインの深さのほかの口に、錠を持たない資源が付いていれば拒む。
fn admit_pipeline(dxgi: &Dxgi, api: &'static str, pipeline: &Pipeline<Id>) -> Result<(), End> {
    for (slot, id) in pipeline.bound() {
        if slot != Slot::Depth && (dxgi.locked_out(id) || dxgi.view_locked_out(id)) {
            return Err(unsupported(api, D3d11Case::KeyedUnheld));
        }
    }
    Ok(())
}

/// 命令を行うか。持たない資源を読み書きする写し・消し・更新・解き・段作りは行わない。
///
/// # 契約
/// - 拒む: 錠を持たない資源を口 (深さのほか) や引数のバッファや数の行き先に持つ描画と Dispatch と数の写しは `End`
/// - 後: 写し・消し・更新・解き・段作りは、持たない資源があれば偽 @test(sake::guests d3d11keyedbind::the_default_host_matches_windows) @test(sake::guests d3d11keyeddraw::the_default_host_matches_windows)
pub(super) fn admit(dxgi: &Dxgi, api: &'static str, command: &Command) -> Result<bool, End> {
    let moves = matches!(command, Command::Fill { .. } | Command::Write { .. } | Command::Copy { .. } | Command::Resolve { .. } | Command::Mips { .. });
    if moves {
        return Ok(!command.objects().into_iter().any(|id| dxgi.locked_out(id)));
    }
    // 違う命令の欄を一つの束縛にする or パターンは Flux が落ちるので、命令ごとに見る。
    if let Command::Draw { pipeline, .. } = command {
        admit_pipeline(dxgi, api, pipeline)?;
    }
    if let Command::Dispatch { pipeline, .. } = command {
        admit_pipeline(dxgi, api, pipeline)?;
    }
    if let Command::Indirect { pipeline, arguments, .. } = command {
        admit_pipeline(dxgi, api, pipeline)?;
        admit_buffer(dxgi, api, *arguments)?;
    }
    if let Command::DispatchIndirect { pipeline, arguments, .. } = command {
        admit_pipeline(dxgi, api, pipeline)?;
        admit_buffer(dxgi, api, *arguments)?;
    }
    if let Command::CopyCount { into, .. } = command {
        admit_buffer(dxgi, api, *into)?;
    }
    Ok(true)
}

/// 引数のバッファや数の行き先 `id` の錠を持たなければ拒む。
fn admit_buffer(dxgi: &Dxgi, api: &'static str, id: Id) -> Result<(), End> {
    if dxgi.locked_out(id) { Err(unsupported(api, D3d11Case::KeyedUnheld)) } else { Ok(()) }
}
