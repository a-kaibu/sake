//! 再起動の予定 (Session Manager の PendingFileRenameOperations) を足す、kernel32 の `MoveFileEx` のための入口。

use sake::end::End;
use sake::guest::Va;
use sake::win::Reply;
use sake::win::abi::{self, Guest};
use sake::win::api::{Api, api, unsupported};
use sake::win::args::Flags;
use sake::win::ctx::Ctx;
use sake_kernel32_core::movefile::{Pending, appended};

use sake::win::handles::key::KeyId;

use super::tree::{Data, Registry, Root, TextKind, Value, folded, units};
use crate::Advapi32;
use crate::cases::Advapi32Case;

/// 入口。
pub(crate) const ENTRY: Api = api!(Advapi32, "PostponeRename", postpone);

/// 値の名前。
const NAME: &str = "PendingFileRenameOperations";
/// 一つの文字列の上限 (単位)。
const LIMIT: usize = 0x8000;

/// Session Manager のキー。
fn session_manager(registry: &mut Registry) -> Option<KeyId> {
    let mut key = registry.root(Root::Machine);
    for name in ["SYSTEM", "CurrentControlSet", "Control", "Session Manager"] {
        key = *registry.node(key)?.children.get(&folded(&units(name)))?;
    }
    Some(key)
}

/// `(元, 先, 元が在ったか)` の予定を足して、元が在ったかを返す。
fn postpone(ctx: &mut Ctx<'_, '_, Advapi32>, (source, target, present): (Va, Va, Flags)) -> Result<Reply, End> {
    let api = "PostponeRename";
    let unreadable = || unsupported(api, Advapi32Case::UnreadableArgs);
    let mut read = |at: Va| -> Result<Vec<u16>, End> {
        let text = abi::read_wide(ctx.process(), ctx.env(), at, LIMIT).or_unsupported(api, Advapi32Case::UnreadableArgs)?;
        Ok(text.ok_or_else(unreadable)?.units().to_vec())
    };
    let pending = Pending { source: read(source)?, target: read(target)? };
    let now = ctx.env().host.wall().utc;
    let registry = &mut ctx.dll_mut().registry;
    let key = session_manager(registry).ok_or_else(unreadable)?;
    let name = units(NAME);
    let node = registry.node_mut(key).ok_or_else(unreadable)?;
    let at = node.value_index(&name);
    let existing = match at.and_then(|at| node.values.get(at)).map(|value| &value.data) {
        Some(Data::Text(TextKind::Multi, existing)) => existing.as_slice(),
        Some(Data::Text(..) | Data::Bytes(..)) | None => &[],
    };
    let data = Data::Text(TextKind::Multi, appended(existing, &pending));
    match at.and_then(|at| node.values.get_mut(at)) {
        Some(value) => value.data = data,
        None => node.values.push(Value { name, data }),
    }
    registry.touch(key, now);
    Ok(Reply::Return(present.0))
}
