//! `MoveFileExA`・`W`。処理は [`sake_kernel32_core::movefile::call`] で、再起動の予定は advapi32 の入口にレジストリへ書かせる。

use sake::end::End;
use sake::guest::Va;
use sake::win::Reply;
use sake::win::api::{Api, Dll, FALSE, Widths, api, unsupported};
use sake::win::callback::{Arg, Callback};
use sake::win::ctx::Ctx;
use sake_winload::spelling::shown;
use core::fmt::Debug;
use sake::win::step::{Arrived, Ask, Carried, Carry, Guest, Keep};
use sake_save::Save;
use sake::host::{HostPath, StorageError};
use sake_kernel32_core::movefile::call::{MoveAsk, MoveFileEx, View};
use sake_kernel32_core::movefile::{Marked, pending};

use sake::win::kernel32::Kernel32;
use sake::win::cases::Kernel32Case;
use sake_winapi::encoding::Encoding;
use crate::folders::{Named, read_path_in};
use crate::look::length_of;
use crate::path::terminated;

/// `MoveFileExA`・`W`。
pub static APIS: [Api; 2] = [
    Api { widths: Widths::Narrow, ..api!(Kernel32, "MoveFileExA", step(view) MoveFileEx<Moving, 1>) },
    api!(Kernel32, "MoveFileExW", step(view) MoveFileEx<Moving, 2>),
];

/// 借りる状態。
fn view<'a>(ctx: &'a mut Ctx<'_, '_, Kernel32>) -> View<'a> {
    let process = ctx.process();
    let elevated = ctx.core().start.elevated;
    let (_, _, env) = ctx.parts();
    View { guest: Guest::new(env, process), elevated }
}

/// 名前 `name` の道筋。読めないか拒む名前はその答え。
fn path(ctx: &mut Ctx<'_, '_, Kernel32>, api: &'static str, name: Va, chars: Encoding) -> Result<Result<HostPath, Reply>, End> {
    match read_path_in(ctx, api, name.get(), chars)? {
        Named::Path(path) if path.parts().is_empty() => Err(unsupported(api, Kernel32Case::PathWithoutName)),
        Named::Path(path) => Ok(Ok(path)),
        Named::Fail(error) => ctx.fail(error, FALSE).map(Err),
        Named::Raise(reply) => Ok(Err(reply)),
    }
}

/// ファイルかディレクトリが在るか。
fn exists(ctx: &mut Ctx<'_, '_, Kernel32>, path: &HostPath) -> bool {
    matches!(length_of(ctx, path), Ok(_) | Err(StorageError::IsDirectory))
}

/// 親のディレクトリが在るか (根は在る)。
fn parent_exists(ctx: &mut Ctx<'_, '_, Kernel32>, path: &HostPath) -> bool {
    match path.parts().split_last() {
        Some((_, parent)) if !parent.is_empty() => matches!(length_of(ctx, &HostPath::new(parent.to_vec())), Err(StorageError::IsDirectory)),
        Some(_) | None => true,
    }
}

/// [`MoveAsk`] を運ぶ型。
#[derive(Debug)]
struct Moving(MoveAsk);

impl From<MoveAsk> for Moving {
    fn from(ask: MoveAsk) -> Self {
        Self(ask)
    }
}

impl Ask for Moving {
    type Reply = bool;
}

impl Carry<Kernel32> for Moving {
    fn carry<N: Save + Clone + Debug + 'static>(self, ctx: &mut Ctx<'_, '_, Kernel32>, keep: Keep<N>) -> Result<Carried<bool, N>, End> {
        let chars = |wide| if wide { (Encoding::Wide, "MoveFileExW") } else { (Encoding::Ansi, "MoveFileExA") };
        match self.0 {
            MoveAsk::Immediate { from, to, flags, wide } => {
                let (chars, api) = chars(wide);
                super::move_file_ex(ctx, api, chars, (from, to, flags)).map(Carried::Later)
            }
            MoveAsk::Postpone { from, to, replace, wide } => {
                let (chars, api) = chars(wide);
                let from = match path(ctx, api, from, chars)? {
                    Ok(from) => from,
                    Err(reply) => return Ok(Carried::Later(reply)),
                };
                let to = match to {
                    Some(to) => match path(ctx, api, to, chars)? {
                        Ok(to) => Some(to),
                        Err(reply) => return Ok(Carried::Later(reply)),
                    },
                    None => None,
                };
                let non_ascii = || unsupported(api, Kernel32Case::NonAsciiName);
                let present = exists(ctx, &from);
                let source = shown(&from).ok_or_else(non_ascii)?;
                let target = match &to {
                    Some(to) => Some((shown(to).ok_or_else(non_ascii)?, parent_exists(ctx, to))),
                    None => None,
                };
                let marked = target.as_ref().map(|(path, present)| Marked { path, present: *present });
                let entry = pending(Marked { path: &source, present }, marked, replace);
                let target = ctx.entry_address(Dll::Advapi32, "PostponeRename")?;
                let args = vec![Arg::Block(terminated(&entry.source)), Arg::Block(terminated(&entry.target)), Arg::Value(u32::from(present))];
                Ok(Carried::Later(Reply::Call(Callback { target, args: args.into(), then: keep.then() })))
            }
        }
    }

    fn received(arrived: Arrived<'_>) -> Result<bool, End> {
        Ok(arrived.result()? != 0)
    }
}
