//! 再起動の予定 (Session Manager の PendingFileRenameOperations) を足す、kernel32 の `MoveFileEx` のための入口。

#[cfg(test)]
mod tests;

use sake_kernel32_core::movefile::{Pending, appended};
use sake_winapi::args::Flags;
use sake_winapi::guest::Va;
use sake_winapi::step::{Answer, Halt, refuse_fault};

use crate::cases::RegistryCase;
use crate::keys::{Keys, lost, refused};
use crate::machine::SESSION_MANAGER;
use crate::tree::{Data, Root, TextKind, Value, units};

/// 値の名前。
const PENDING: &str = "PendingFileRenameOperations";
/// 一つの文字列の上限 (単位)。
const LIMIT: usize = 0x8000;

/// `(元, 先, 元が在ったか)` の予定を足して、元が在ったかを返す。
///
/// # 契約
/// - 拒む: 読めない名前
/// - 後: 値 [`PENDING`] の後ろに一組を足す @test(postponed_pairs_queue_in_order) @test(sake::guests instcalls::the_default_host_matches_windows)
///
/// # Errors
///
/// 上の拒むもの。
pub fn postpone_rename(mut keys: Keys<'_>, (source, target, present): (Va, Va, Flags)) -> Result<Answer, Halt> {
    let mut read = |at: Va| {
        let text = refuse_fault(keys.guest.wide_string(at, LIMIT), RegistryCase::UnreadableArgs)?;
        text.ok_or_else(|| refused(RegistryCase::UnreadableArgs))
    };
    let pending = Pending { source: read(source)?, target: read(target)? };
    let machine = keys.root(Root::Machine);
    let key = keys.registry.path(machine, &SESSION_MANAGER);
    let node = keys.registry.node_mut(key).ok_or(lost())?;
    let name = units(PENDING);
    let existing = match node.named(&name) {
        Some(Value { data: Data::Text(TextKind::Multi, existing), .. }) => existing.as_slice(),
        Some(Value { data: Data::Text(..) | Data::Bytes(..), .. }) | None => &[],
    };
    let data = Data::Text(TextKind::Multi, appended(existing, &pending));
    node.values.store(name, data);
    keys.registry.touch(key, keys.now);
    Ok(Answer::new(present.0))
}
