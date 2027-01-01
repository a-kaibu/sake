//! 写像の表 ([`sake_kernel32_core::mapping::table`]) の、裏のファイルをこの記憶域の道筋で持つ形と、実体の放し方。

use sake_kernel32_core::mapping::table::{self, Unused};

use crate::end::End;
use crate::host::FoldedPath;

/// 写像の表 (システム全体で一つ)。
pub type Mappings = table::Mappings<FoldedPath>;
pub use table::ImagePages;

/// 使われなくなった写像の実体の参照を、持つプロセスのうち生きているものから放す (終了したプロセスの参照は kome が放した)。
///
/// # 契約
/// - 拒む: kome が放すのを拒めば `End`
/// - 後: 生きているプロセスの持つ実体の参照を全て放した @test(sake::guests filemap2::the_default_host_matches_windows) @test(sake::guests sharemap::the_default_host_matches_windows)
/// - 失敗: 変えうる env — 途中のプロセスまで放して止まる
pub fn release(env: &mut crate::win::Env<'_>, files: &mut crate::svc::files::Files, unused: Unused) -> Result<(), End> {
    files.unimage(unused.key.number());
    for holder in unused.holders {
        if env.kernel.process_phase(holder) == Ok(kome::ProcessPhase::Alive) {
            env.kernel.release_backing(holder, unused.backing)?;
        }
    }
    Ok(())
}
