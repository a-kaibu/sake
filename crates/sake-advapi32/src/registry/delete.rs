//! キーを消す関数 (RegDeleteKeyA・RegDeleteKeyExA・RegDeleteTreeA と W 版)。

use sake::end::End;
use sake::guest::Va;
use sake::win::{Reply, state};
use sake::win::api::unsupported;
use sake::win::args::{AccessMask, Hkey, Reserved};
use sake::win::ctx::Ctx;
use sake::win::handles::key::KeyId;
use sake_kernel32::folders::Chars;

use crate::Advapi32;
use crate::cases::Advapi32Case;

use super::{ACCESS_DENIED, FILE_NOT_FOUND, INVALID_HANDLE, INVALID_PARAMETER, Opened, read_name, Registry, resolve, SUCCESS};
use super::answers::{View, view_of};
use super::create::now;
use super::names::{Spelling, walk};
use super::tree::{Known, Node, Root};

/// A 版で答えるキーの名前のバイト (終わりの 0 を含めない)。
pub(super) fn ansi_name(api: &'static str, name: &[u16]) -> Result<Vec<u8>, End> {
    name.iter().map(|unit| u8::try_from(*unit).ok().filter(u8::is_ascii).ok_or(unsupported(api, Advapi32Case::NonAsciiName))).collect()
}

/// `from` の下の名前のキー (空の名前は `from` 自身) を消す。子のあるキーは消さない。ハンドルの権利は問わない。
#[flux_rs::spec(fn(&mut Ctx<Advapi32>, &str, KeyId, &[u16]) -> Result<Reply, End>)]
pub(super) fn delete_named(ctx: &mut Ctx<'_, '_, Advapi32>, api: &'static str, from: KeyId, name: &[u16]) -> Result<Reply, End> {
    let Some(id) = walk(&ctx.dll().registry, api, from, name, Spelling::Strict)? else { return Ok(Reply::Return(FILE_NOT_FOUND)) };
    if !removable(&ctx.dll().registry, api, id)?.children.is_empty() {
        return Ok(Reply::Return(ACCESS_DENIED));
    }
    let now = now(ctx);
    ctx.dll_mut().registry.remove(id, now);
    Ok(Reply::Return(SUCCESS))
}

/// 消せるキー (中身を全て知っているキー)。
pub(super) fn removable<'a>(registry: &'a Registry, api: &'static str, id: KeyId) -> Result<&'a Node, End> {
    let node = registry.node(id).ok_or(state("レジストリのキー"))?;
    match node.known {
        Known::All => Ok(node),
        Known::Values | Known::Names | Known::Partial | Known::Installed => Err(unsupported(api, Advapi32Case::WindowsKeyValuesAndOrder)),
    }
}

/// RegDeleteKeyExA と RegDeleteKeyExW (印の無い RegDeleteKeyA と RegDeleteKeyW も同じ): `access` の WOW64 の印でキーの見え方を選ぶ。
#[flux_rs::spec(fn(&mut Ctx<Advapi32>, &str, Chars, (Hkey, Va, AccessMask, Reserved)) -> Result<Reply, End>)]
pub(super) fn delete_key_ex(ctx: &mut Ctx<'_, '_, Advapi32>, api: &'static str, chars: Chars, (key, name, access, reserved): (Hkey, Va, AccessMask, Reserved)) -> Result<Reply, End> {
    let Some(view) = view_of(key.0, access.0) else { return Err(unsupported(api, Advapi32Case::Wow64KeyView)) };
    if name.get() == 0 || reserved.0 != 0 {
        return Ok(Reply::Return(INVALID_PARAMETER));
    }
    let name = read_name(ctx, api, chars, name)?;
    let Some(Opened { id: from, .. }) = resolve(ctx, api, key)? else { return Ok(Reply::Return(INVALID_HANDLE)) };
    let from = match view {
        View::Own => from,
        View::Machine64 => ctx.dll_mut().registry.root(Root::Machine64),
        View::Machine32 => ctx.dll_mut().registry.root(Root::Machine),
        View::Both => return Ok(Reply::Return(INVALID_PARAMETER)),
    };
    delete_named(ctx, api, from, &name)
}

/// RegDeleteTreeA と RegDeleteTreeW: 名前があればそのキーを下ごと消し、空か NULL なら `key` の下のキーと値を消す。
/// ハンドルに値を読む権利が無いか、値があるのに書く権利が無ければ、下のキーだけを消して ERROR_ACCESS_DENIED
/// (guest/regops.golden)。
#[flux_rs::spec(fn(&mut Ctx<Advapi32>, &str, Chars, (Hkey, Va)) -> Result<Reply, End>)]
pub(super) fn delete_tree(ctx: &mut Ctx<'_, '_, Advapi32>, api: &'static str, chars: Chars, (key, name): (Hkey, Va)) -> Result<Reply, End> {
    let name = read_name(ctx, api, chars, name)?;
    let Some(Opened { id: from, rights }) = resolve(ctx, api, key)? else { return Ok(Reply::Return(INVALID_HANDLE)) };
    let Some(top) = walk(&ctx.dll().registry, api, from, &name, Spelling::Strict)? else { return Ok(Reply::Return(FILE_NOT_FOUND)) };
    let registry = &ctx.dll().registry;
    let mut below = Vec::new();
    let mut pending = vec![top];
    while let Some(id) = pending.pop() {
        pending.extend(removable(registry, api, id)?.children.values().copied());
        below.push(id);
    }
    let now = now(ctx);
    let registry = &mut ctx.dll_mut().registry;
    // 親を子より先に積んだので、後ろから消すと子のないキーになっている。`top` は `below` の先頭。
    for id in below.into_iter().skip(usize::from(name.is_empty())).rev() {
        registry.remove(id, now);
    }
    if name.is_empty() {
        let values = &mut registry.node_mut(top).ok_or(state("レジストリのキー"))?.values;
        let allowed = rights.query() && (values.is_empty() || rights.set());
        if !allowed {
            return Ok(Reply::Return(ACCESS_DENIED));
        }
        if !values.is_empty() {
            values.clear();
            registry.touch(top, now);
        }
    }
    Ok(Reply::Return(SUCCESS))
}

#[flux_rs::spec(fn(&mut Ctx<Advapi32>, (Hkey, Va)) -> Result<Reply, End>)]
pub(super) fn reg_delete_key_a(ctx: &mut Ctx<'_, '_, Advapi32>, args: (Hkey, Va)) -> Result<Reply, End> {
    delete_key_ex(ctx, "RegDeleteKeyA", Chars::Ansi, (args.0, args.1, AccessMask(0), Reserved(0)))
}

#[flux_rs::spec(fn(&mut Ctx<Advapi32>, (Hkey, Va)) -> Result<Reply, End>)]
pub(super) fn reg_delete_key_w(ctx: &mut Ctx<'_, '_, Advapi32>, args: (Hkey, Va)) -> Result<Reply, End> {
    delete_key_ex(ctx, "RegDeleteKeyW", Chars::Wide, (args.0, args.1, AccessMask(0), Reserved(0)))
}

#[flux_rs::spec(fn(&mut Ctx<Advapi32>, (Hkey, Va, AccessMask, Reserved)) -> Result<Reply, End>)]
pub(super) fn reg_delete_key_ex_a(ctx: &mut Ctx<'_, '_, Advapi32>, args: (Hkey, Va, AccessMask, Reserved)) -> Result<Reply, End> {
    delete_key_ex(ctx, "RegDeleteKeyExA", Chars::Ansi, args)
}

#[flux_rs::spec(fn(&mut Ctx<Advapi32>, (Hkey, Va, AccessMask, Reserved)) -> Result<Reply, End>)]
pub(super) fn reg_delete_key_ex_w(ctx: &mut Ctx<'_, '_, Advapi32>, args: (Hkey, Va, AccessMask, Reserved)) -> Result<Reply, End> {
    delete_key_ex(ctx, "RegDeleteKeyExW", Chars::Wide, args)
}

#[flux_rs::spec(fn(&mut Ctx<Advapi32>, (Hkey, Va)) -> Result<Reply, End>)]
pub(super) fn reg_delete_tree_a(ctx: &mut Ctx<'_, '_, Advapi32>, args: (Hkey, Va)) -> Result<Reply, End> {
    delete_tree(ctx, "RegDeleteTreeA", Chars::Ansi, args)
}

#[flux_rs::spec(fn(&mut Ctx<Advapi32>, (Hkey, Va)) -> Result<Reply, End>)]
pub(super) fn reg_delete_tree_w(ctx: &mut Ctx<'_, '_, Advapi32>, args: (Hkey, Va)) -> Result<Reply, End> {
    delete_tree(ctx, "RegDeleteTreeW", Chars::Wide, args)
}
