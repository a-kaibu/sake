//! 資源の書き換え (kernel32 の `BeginUpdateResourceA`・`UpdateResourceA`・`EndUpdateResourceA` と W 版)。
//!
//! 開いた時点のファイルの資源を覚え、`UpdateResource` はその表を変え、`EndUpdateResource` がその時のファイルを読んで資源の
//! 節を書き直した内容で置き換える ([`sake_pe::update`])。更新のハンドルは Windows と同じくプロセスのヒープの番地で、
//! CloseHandle のハンドルではない。規則は全て Windows 実機で測った (guest/upres.golden)。

use sake::win::kernel32::needs;
use sake_pe::update::ResourceId;
use sake::end::End;
use sake::guest::Va;
use sake::host::HostPath;
use sake::pe::{Key, MAX_IMAGE};
use sake::svc::attributes;
use sake::win::{Reply, abi, access_violation, state};
use sake::win::abi::Guest;
use sake::win::api::{Api, FALSE, TRUE, api, unsupported};
use sake::win::args::{Bool32, DataLength, Number};
use sake::win::cases::Kernel32Case;
use sake::win::ctx::Ctx;
use sake::win::error::WinError;
use sake::win::handles::Handle;
use sake::win::kernel32::Kernel32;
use crate::folders::{Chars, Named, read_path_in, read_text};
use sake::win::kernel32::look::{Kind, marks_of_name};
use crate::look::kind_of;
use sake::win::kernel32::mapping::held;
use crate::names::name_page;
use sake::win::kernel32::path::{Ending, decode};
use crate::path::resolve_wide;
use crate::relocate::guarded;
use sake::text::Wide;
use sake::win::kernel32::resupdate::{Missing, Stage, Update, read};

/// 関数の表。
pub static APIS: [Api; 6] = [
    api!(Kernel32, "BeginUpdateResourceA", begin_update_resource_a),
    api!(Kernel32, "BeginUpdateResourceW", begin_update_resource_w),
    api!(Kernel32, "UpdateResourceA", update_resource_a),
    api!(Kernel32, "UpdateResourceW", update_resource_w),
    api!(Kernel32, "EndUpdateResourceA", end_update_resource_a),
    api!(Kernel32, "EndUpdateResourceW", end_update_resource_w),
];

/// 利用者の番地の終わり。
const USER_END: u32 = 0x8000_0000;

/// 固定のブロックとして見たハンドルから、`UpdateResource`・`EndUpdateResource` が最初に読む欄までのバイトの数。
const UPDATE_FIELD: u32 = 0x18;

/// 資源の名前の最も長い文字の数 (ディレクトリの文字列の長さは 16 ビット)。
const NAME_LIMIT: usize = 0xFFFF;

fn begin_update_resource_a(ctx: &mut Ctx<'_, '_, Kernel32>, (name, discard): (Va, Bool32)) -> Result<Reply, End> {
    begin(ctx, "BeginUpdateResourceA", Chars::Ansi, name, discard)
}

fn begin_update_resource_w(ctx: &mut Ctx<'_, '_, Kernel32>, (name, discard): (Va, Bool32)) -> Result<Reply, End> {
    begin(ctx, "BeginUpdateResourceW", Chars::Wide, name, discard)
}

/// 名前のファイルを開けるかを確かめ、中身を読む。
fn begin(ctx: &mut Ctx<'_, '_, Kernel32>, api: &'static str, chars: Chars, name: Va, discard: Bool32) -> Result<Reply, End> {
    if name.get() == 0 {
        return ctx.fail(WinError::INVALID_PARAMETER, 0);
    }
    match read_text(ctx, api, name.get(), chars)? {
        Ok(text) if text.units().is_empty() => return ctx.fail(WinError::INVALID_PARAMETER, 0),
        Ok(_) => {}
        Err(reply) => return Ok(reply),
    }
    let path = match read_path_in(ctx, api, name.get(), chars)? {
        Named::Path(path) => path,
        Named::Fail(error) => return ctx.fail(error, 0),
        Named::Raise(reply) => return Ok(reply),
    };
    match kind_of(ctx, &path, Ending::Name)? {
        Ok(Kind::File) => {}
        Ok(Kind::Directory) => return ctx.fail(WinError::WRITE_PROTECT, 0),
        Err(error) => return ctx.fail(error, 0),
    }
    let marks = marks_of_name(ctx, &path.folded());
    if guarded(marks, attributes::READONLY | attributes::HIDDEN | attributes::SYSTEM) {
        return ctx.fail(WinError::WRITE_PROTECT, 0);
    }
    let stage = Stage::Begin { path: path.clone(), discard: discard.0 != 0 };
    read(ctx, api, &path, stage, Missing::File)
}

/// UpdateResource の引数。
type UpdateArgs = (Handle, Va, Va, Number, Va, DataLength);

fn update_resource_a(ctx: &mut Ctx<'_, '_, Kernel32>, args: UpdateArgs) -> Result<Reply, End> {
    update_resource(ctx, "UpdateResourceA", Chars::Ansi, args)
}

fn update_resource_w(ctx: &mut Ctx<'_, '_, Kernel32>, args: UpdateArgs) -> Result<Reply, End> {
    update_resource(ctx, "UpdateResourceW", Chars::Wide, args)
}

fn update_resource(ctx: &mut Ctx<'_, '_, Kernel32>, api: &'static str, chars: Chars, (handle, kind, name, language, data, size): UpdateArgs) -> Result<Reply, End> {
    if kind.get() == 0 || name.get() == 0 {
        return ctx.fail(WinError::INVALID_PARAMETER, FALSE);
    }
    // A 版は文字列を UTF-16 へ直してから、データと大きさの食い違いとハンドルを見る。W 版は文字列を後で読む。
    let mismatched = (data.get() == 0) != (size.0 == 0);
    let read = match chars {
        Chars::Ansi => match keys(ctx, api, chars, [kind, name])? {
            Ok(read) => updatable(ctx, handle, mismatched)?.map(|()| read),
            Err(reply) => Err(reply),
        },
        Chars::Wide => match updatable(ctx, handle, mismatched)? {
            Ok(()) => keys(ctx, api, chars, [kind, name])?,
            Err(reply) => Err(reply),
        },
    };
    let [kind, name] = match read {
        Ok(read) => read,
        Err(reply) => return Ok(reply),
    };
    let leaf = if data.get() == 0 {
        None
    } else {
        if size.0 > MAX_IMAGE {
            return ctx.fail(WinError::NOT_ENOUGH_MEMORY, FALSE);
        }
        match ctx.read_vec_or_raise(data, usize::try_from(size.0).map_err(|_| state("32 ビットのホストの大きさ"))?)? {
            Ok(bytes) => Some(bytes),
            Err(reply) => return Ok(reply),
        }
    };
    let [low, high, ..] = language.0.to_le_bytes();
    let id = ResourceId { kind, name, language: u16::from_le_bytes([low, high]) };
    let open = ctx.dll_mut().updates.open.get_mut(&handle.0).ok_or(state("確かめた更新が無い"))?;
    if open.poisoned {
        return ctx.fail(WinError::INTERNAL_ERROR, FALSE);
    }
    match leaf {
        Some(leaf) => open.tree.set(id, leaf),
        None => {
            if !open.tree.delete(&id) {
                open.poisoned = true;
                return ctx.fail(WinError::INVALID_PARAMETER, FALSE);
            }
        }
    }
    ctx.set_last_error(WinError::SUCCESS)?;
    Ok(Reply::Return(TRUE))
}

/// 資源の種類か名前の引数 `given`。0x10000 未満は番号、他は文字列で、ASCII の英小文字は大文字にする。読めなければ例外。
fn key(ctx: &mut Ctx<'_, '_, Kernel32>, api: &'static str, chars: Chars, given: Va) -> Result<Result<Key, Reply>, End> {
    if let [low, high, 0, 0] = given.get().to_le_bytes() {
        return Ok(Ok(Key::Id(u16::from_le_bytes([low, high]))));
    }
    let at = ctx.at();
    let too_long = || unsupported(api, Kernel32Case::UpdateNameTooLong);
    let units = match chars {
        Chars::Ansi => {
            let text = match abi::read_name(ctx.process(), ctx.env(), given, NAME_LIMIT, too_long()).or_fault()? {
                Ok(text) => text,
                Err(fault) => return Ok(Err(Reply::Raise(access_violation(at.eip, fault)))),
            };
            decode(&text, name_page(ctx)).map_err(|error| crate::folders::tree::refused(api, error))?
        }
        Chars::Wide => match abi::read_wide(ctx.process(), ctx.env(), given, NAME_LIMIT.saturating_add(1)).or_fault()? {
            Ok(Some(text)) => text.units().to_vec(),
            Ok(None) => return Err(too_long()),
            Err(fault) => return Ok(Err(Reply::Raise(access_violation(at.eip, fault)))),
        },
    };
    let mut upper = Vec::with_capacity(units.len());
    for unit in units {
        upper.push(match unit {
            0x61..=0x7A => unit.wrapping_sub(0x20),
            _ => unit,
        });
    }
    Ok(Ok(Key::Name(upper)))
}

fn end_update_resource_a(ctx: &mut Ctx<'_, '_, Kernel32>, (handle, discard): (Handle, Bool32)) -> Result<Reply, End> {
    end(ctx, "EndUpdateResourceA", handle, discard)
}

fn end_update_resource_w(ctx: &mut Ctx<'_, '_, Kernel32>, (handle, discard): (Handle, Bool32)) -> Result<Reply, End> {
    end(ctx, "EndUpdateResourceW", handle, discard)
}

/// ハンドルを固定した結果。
enum Held {
    /// 開いている更新。
    Open,
    /// どの更新も指さず、固定しても番地が得られない。
    Nothing,
    /// 固定のブロックとして読もうとして例外になった。
    Raised(Reply),
}

/// 更新のハンドル `handle` を、Windows の `GlobalLock` と同じく見る。開いていないハンドルは、下 3 ビットが 4 の
/// 動かせるブロックの手か利用者の番地でなければ固定のブロックの番地で、0x18 バイト先の欄を読む。
fn locked(ctx: &mut Ctx<'_, '_, Kernel32>, handle: Handle) -> Result<Held, End> {
    if ctx.dll().updates.open.contains_key(&handle.0) {
        return Ok(Held::Open);
    }
    if handle.0 == 0 || handle.0 & 7 == 4 || handle.0 >= USER_END {
        return Ok(Held::Nothing);
    }
    Ok(match ctx.read_vec_or_raise(Va::new(handle.0.wrapping_add(UPDATE_FIELD)), 4)? {
        Ok(_) => Held::Nothing,
        Err(reply) => Held::Raised(reply),
    })
}

/// `UpdateResource` の種類と名前を順に読む。読めなければ例外の返し。
fn keys(ctx: &mut Ctx<'_, '_, Kernel32>, api: &'static str, chars: Chars, [kind, name]: [Va; 2]) -> Result<Result<[Key; 2], Reply>, End> {
    Ok(match key(ctx, api, chars, kind)? {
        Ok(kind) => key(ctx, api, chars, name)?.map(|name| [kind, name]),
        Err(reply) => Err(reply),
    })
}

/// データと大きさが食い違う (`mismatched`) か `handle` が開いている更新でなければ、`UpdateResource` の返し。
/// 食い違いはハンドルより先に断る。
fn updatable(ctx: &mut Ctx<'_, '_, Kernel32>, handle: Handle, mismatched: bool) -> Result<Result<(), Reply>, End> {
    if mismatched {
        return Ok(Err(ctx.fail(WinError::INVALID_PARAMETER, FALSE)?));
    }
    Ok(match locked(ctx, handle)? {
        Held::Open => Ok(()),
        Held::Nothing => Err(ctx.fail(WinError::INVALID_PARAMETER, FALSE)?),
        Held::Raised(reply) => Err(reply),
    })
}

/// 更新を閉じる。捨てなければ今のファイルを読み、資源の節を書き直して置き換える。
fn end(ctx: &mut Ctx<'_, '_, Kernel32>, api: &'static str, handle: Handle, discard: Bool32) -> Result<Reply, End> {
    if handle.0 == 0 {
        return ctx.fail(WinError::INVALID_PARAMETER, FALSE);
    }
    let Some(open) = ctx.dll().updates.open.get(&handle.0) else {
        return match locked(ctx, handle)? {
            // 固定できないハンドルを捨てるのは、何も書かずに成功する。
            Held::Nothing if discard.0 != 0 => {
                ctx.set_last_error(WinError::SUCCESS)?;
                Ok(Reply::Return(TRUE))
            }
            Held::Open | Held::Nothing => ctx.fail(WinError::INVALID_HANDLE, FALSE),
            Held::Raised(reply) => Ok(reply),
        };
    };
    if discard.0 == 0 && open.poisoned {
        return ctx.fail(WinError::INTERNAL_ERROR, FALSE);
    }
    let Update { path, tree, poisoned: _ } = ctx.dll_mut().updates.open.remove(&handle.0).ok_or(state("確かめた更新が無い"))?;
    ctx.heap_return(handle.0, "資源の書き換えのハンドル")?;
    if discard.0 != 0 {
        ctx.set_last_error(WinError::SUCCESS)?;
        return Ok(Reply::Return(TRUE));
    }
    let folded = path.folded();
    if running(ctx, &path) {
        return ctx.fail(WinError::ACCESS_DENIED, FALSE);
    }
    if ctx.core().files.held_at(&folded) || held(ctx, &folded).is_some() {
        return ctx.fail(WinError::OPEN_FAILED, FALSE);
    }
    // 途中で読み取り専用にしたファイルは置き換えない (隠しとシステムの属性は置き換えた新しいファイルには残らない)。
    let marks = marks_of_name(ctx, &folded);
    if guarded(marks, attributes::READONLY) {
        return ctx.fail(WinError::ACCESS_DENIED, FALSE);
    }
    let stage = Stage::End { path: path.clone(), tree, data: Vec::new() };
    read(ctx, api, &path, stage, Missing::Output)
}

/// `path` が動いているプロセスの実行ファイルか読み込んだ DLL か。
fn running(ctx: &Ctx<'_, '_, Kernel32>, path: &HostPath) -> bool {
    let folded = path.folded();
    let mut paths = vec![ctx.dll().process_text.exe_units()];
    for module in needs::modules(ctx) {
        paths.push(module.path.encode_utf16().collect());
    }
    paths.into_iter().any(|units| resolve_wide(&Wide::new(units), &ctx.dll().current_dir).is_ok_and(|loaded| loaded.folded() == folded))
}
