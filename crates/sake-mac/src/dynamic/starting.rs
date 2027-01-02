//! 入口に渡すスタックと、`+load` を呼んでから入口へ移る表。

use sake_files::Files;
use sake_files::store::Store;
use sake_guestmem::region::Region;
use sake_mac_core::libsystem;
use sake_mac_core::objc;
use sake_mac_core::objc::image::Loading;
use sake_mac_core::objc::library::{Startup, startup_table};
use sake_macho::Image;
use sake_mem::guest::len64;

use super::{LIBRARY, Linked, OBJC, unhandled};
use crate::end::{self, End, Signal};
use crate::mman::ProcessMemory;

/// 入口の呼び方と、その RSP。
#[derive(Clone, Copy)]
pub(super) enum Enter {
    /// `main(argc, argv, envp, apple)` を呼ぶ。
    Main(u64),
    /// 実行ファイルの `start` へ移る。引数の数が RSP の先頭。
    Start(u64),
}

impl Enter {
    pub(super) const fn pointer(self) -> u64 {
        match self {
            Self::Main(at) | Self::Start(at) => at,
        }
    }
}

/// `+load` の呼び出しがあれば、libobjc のデータの頁に表を足して、その番地を返す。
pub(super) fn startup(library: &mut objc::library::Library, calls: &[Loading], entry: u64) -> Result<Option<u64>, End> {
    if calls.is_empty() {
        return Ok(None);
    }
    library.data.resize(library.data.len().next_multiple_of(8), 0);
    let at = OBJC.saturating_add(len64(libsystem::PAGE.saturating_add(library.data.len())));
    library.data.extend_from_slice(&startup_table(Startup { table: at, entry }, calls));
    // (表が一枚の頁に収まらない数の `+load` は扱わない)
    if library.data.len() > libsystem::PAGE {
        return Err(unhandled(end::Messaging::Load));
    }
    Ok(Some(at))
}

impl Linked {
    /// 入口に渡すスタックを整える。`LC_MAIN` なら戻り先を積み、`LC_UNIXTHREAD` ならカーネルの置いた形のまま。
    pub(super) fn enter<R: Region, S: Store>(&self, memory: &mut ProcessMemory<'_, R>, files: &mut Files<S>, image: &Image<'_>, arguments: u64) -> Result<Enter, End> {
        if image.main.is_none() {
            return Ok(Enter::Start(arguments));
        }
        // 呼ぶ直前の RSP は 16 の倍数で、入口では戻り先の分だけ下
        let pointer = (arguments & !15).saturating_sub(8);
        let back = LIBRARY.saturating_add(len64(self.library.main_return));
        if memory.copy_out(files, pointer, &back.to_le_bytes())? < 8 {
            return Err(End::Signaled(Signal::Kill));
        }
        Ok(Enter::Main(pointer))
    }
}
