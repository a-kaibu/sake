//! 本体が渡す、待ちか読み書きか手続きが終わった後の続き。続きの中身は、待ちを始めた関数のモジュールにある。

use kome::IoId;
use sake::end::End;
use sake::win::ctx::Ctx;
use sake::win::kernel32::Kernel32;
use sake::win::leaf::{Finished, Hooks, Kernel32Steps};
use sake::win::{Answered, Reply, Whole, state};

/// kernel32 が受ける本体の出来事。
pub(crate) const HOOKS: Hooks = Hooks {
    kernel32: Some(Kernel32Steps {
        waited: crate::wait::resumed,
        read,
        reread,
        overlapped: sake::win::kernel32::overlapped::settled,
        delivered: crate::apc::returned,
        copied: crate::copyex::returned,
    }),
    ..Hooks::NONE
};

/// ファイル全体の読み込みが終わった。
fn read(ctx: &mut Ctx<'_, '_, Kernel32>, reader: Whole, finished: Finished<'_>) -> Result<Answered, End> {
    match reader {
        Whole::Profile => crate::inifile::settled(ctx, finished),
        Whole::Section => crate::mapping::backed::settled(ctx, finished),
        Whole::Update => crate::resupdate::settled(ctx, finished),
        Whole::Library | Whole::Image | Whole::Step | Whole::Opened(_) | Whole::Leaf(_) => Err(state("kernel32 の関数の読み込みでない")),
    }
}

/// ファイル全体の読み込みの待ちが解けた。
fn reread(ctx: &mut Ctx<'_, '_, Kernel32>, reader: Whole, io: IoId) -> Result<Option<Reply>, End> {
    match reader {
        Whole::Profile => crate::inifile::write::resumed(ctx, io),
        Whole::Update => crate::resupdate::resumed(ctx, io),
        Whole::Section | Whole::Library | Whole::Image | Whole::Step | Whole::Opened(_) | Whole::Leaf(_) => Ok(None),
    }
}
