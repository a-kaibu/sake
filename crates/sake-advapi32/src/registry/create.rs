//! キーを作る関数 (RegCreateKeyA・RegCreateKeyExA と W 版)。

use sake::end::End;
use sake::guest::Va;
use sake::win::Reply;
use sake::win::api::unsupported;
use sake::win::args::{AccessMask, Hkey, Options, Reserved};
use sake::win::ctx::Ctx;
use sake::win::handles::key::{KeyId, MAXIMUM_ALLOWED};
use sake::win::portable::{HandleOut, SecurityIn};
use sake_kernel32::folders::Chars;

use crate::Advapi32;
use crate::cases::Advapi32Case;

use super::{BAD_KEY, CREATED_NEW_KEY, hand_out, INVALID_HANDLE, Opened, OPENED_EXISTING_KEY, PREDEFINED_FIRST, put, put_handle, read_name, Registry, resolve, SUCCESS};
use super::answers::{KEY_WOW64_32KEY, KEY_WOW64_64KEY};
use super::names::{child, parts, Spelling};
use super::open::named_under;
use super::tree::Known;

/// 今の時刻 (1601 年からの 100 ナノ秒)。キーを最後に書いた時刻にする。
pub(super) fn now(ctx: &mut Ctx<'_, '_, Advapi32>) -> u64 {
    ctx.env().host.wall().utc
}

/// 名前の並びの先のキーを、無ければ途中も作ってたどる。
#[flux_rs::spec(fn(&mut Registry, &str, KeyId, &[u16], u64) -> Result<(KeyId, bool), End>)]
pub(super) fn create_path(registry: &mut Registry, api: &'static str, from: KeyId, name: &[u16], now: u64) -> Result<(KeyId, bool), End> {
    let list = parts(api, name, Spelling::Strict)?;
    let mut at = from;
    let mut found = 0usize;
    for part in &list {
        match child(registry, api, at, part)? {
            Some(id) => at = id,
            None => break,
        }
        found = found.saturating_add(1);
    }
    let created = found < list.len();
    for part in list.into_iter().skip(found) {
        registry.touch(at, now);
        at = registry.add(at, part, Known::All);
        registry.touch(at, now);
    }
    Ok((at, created))
}

/// RegCreateKeyExA と RegCreateKeyExW。
///
/// # 契約
/// - 拒む: 0 でない reserved・options、クラスの名前、セキュリティ属性、WOW64 の見え方を選ぶ access、空の名前、[`resolve`]・[`parts`]・[`child`] の拒む名前なら `End`
/// - 後: 名前の先のキーを (無ければ途中も) 作って `access` の権利で開き、`*result` にハンドル、`*disposition` に REG_CREATED_NEW_KEY か REG_OPENED_EXISTING_KEY を書いて 0。キーでないハンドルは ERROR_INVALID_HANDLE @test(sake::guests registry::the_default_host_matches_windows) @test(sake::guests regw::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 作った後で書けずに止まる
#[flux_rs::spec(fn(&mut Ctx<Advapi32>, &str, Chars, (Hkey, Va, Reserved, Va, Options, AccessMask, SecurityIn, HandleOut, Va)) -> Result<Reply, End>)]
pub(super) fn create_key_ex(ctx: &mut Ctx<'_, '_, Advapi32>, api: &'static str, chars: Chars, (key, name, reserved, class, options, access, security, result, disposition): (Hkey, Va, Reserved, Va, Options, AccessMask, SecurityIn, HandleOut, Va)) -> Result<Reply, End> {
    if reserved.0 != 0 || options.0 != 0 {
        return Err(unsupported(api, Advapi32Case::NonzeroReservedOrOptions));
    }
    if !read_name(ctx, api, chars, class)?.is_empty() {
        return Err(unsupported(api, Advapi32Case::ClassName));
    }
    if !security.is_null() {
        return Err(unsupported(api, Advapi32Case::SecurityAttributes));
    }
    if access.0 & (KEY_WOW64_64KEY | KEY_WOW64_32KEY) != 0 {
        return Err(unsupported(api, Advapi32Case::Wow64KeyView));
    }
    let name = read_name(ctx, api, chars, name)?;
    if name.is_empty() {
        return Err(unsupported(api, Advapi32Case::EmptyName));
    }
    let Some(Opened { id: from, .. }) = resolve(ctx, api, key)? else {
        return Ok(Reply::Return(INVALID_HANDLE));
    };
    let now = now(ctx);
    let (at, created) = create_path(&mut ctx.dll_mut().registry, api, from, &name, now)?;
    hand_out(ctx, api, at, access, result)?;
    put(ctx, api, disposition, if created { CREATED_NEW_KEY } else { OPENED_EXISTING_KEY })?;
    Ok(Reply::Return(SUCCESS))
}

/// # 契約
/// - 拒む: [`create_key_ex`] の拒むもの
/// - 後: [`create_key_ex`] の A 版の答え @test(sake::guests registry::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 作った後で書けずに止まる
#[flux_rs::spec(fn(&mut Ctx<Advapi32>, (Hkey, Va, Reserved, Va, Options, AccessMask, SecurityIn, HandleOut, Va)) -> Result<Reply, End>)]
pub(super) fn reg_create_key_ex_a(ctx: &mut Ctx<'_, '_, Advapi32>, args: (Hkey, Va, Reserved, Va, Options, AccessMask, SecurityIn, HandleOut, Va)) -> Result<Reply, End> {
    create_key_ex(ctx, "RegCreateKeyExA", Chars::Ansi, args)
}

/// # 契約
/// - 拒む: [`create_key_ex`] の拒むもの
/// - 後: [`create_key_ex`] の W 版の答え @test(sake::guests regw::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 作った後で書けずに止まる
#[flux_rs::spec(fn(&mut Ctx<Advapi32>, (Hkey, Va, Reserved, Va, Options, AccessMask, SecurityIn, HandleOut, Va)) -> Result<Reply, End>)]
pub(super) fn reg_create_key_ex_w(ctx: &mut Ctx<'_, '_, Advapi32>, args: (Hkey, Va, Reserved, Va, Options, AccessMask, SecurityIn, HandleOut, Va)) -> Result<Reply, End> {
    create_key_ex(ctx, "RegCreateKeyExW", Chars::Wide, args)
}

/// RegCreateKeyA と RegCreateKeyW: 全ての権利で作る。空か NULL の名前は、予め決まったキーならそのハンドルをそのまま書き、
/// 開いたキーなら何も書かずに ERROR_BADKEY (guest/regops.golden)。
#[flux_rs::spec(fn(&mut Ctx<Advapi32>, &str, Chars, (Hkey, Va, HandleOut)) -> Result<Reply, End>)]
pub(super) fn create_key(ctx: &mut Ctx<'_, '_, Advapi32>, api: &'static str, chars: Chars, (key, name, result): (Hkey, Va, HandleOut)) -> Result<Reply, End> {
    let Some((opened, name)) = named_under(ctx, api, chars, (key, name, result))? else { return Ok(Reply::Return(INVALID_HANDLE)) };
    if name.is_empty() {
        if key.0 < PREDEFINED_FIRST {
            return Ok(Reply::Return(BAD_KEY));
        }
        put_handle(ctx, api, result, key.0)?;
        return Ok(Reply::Return(SUCCESS));
    }
    let now = now(ctx);
    let (at, _) = create_path(&mut ctx.dll_mut().registry, api, opened.id, &name, now)?;
    hand_out(ctx, api, at, AccessMask(MAXIMUM_ALLOWED), result)?;
    Ok(Reply::Return(SUCCESS))
}

#[flux_rs::spec(fn(&mut Ctx<Advapi32>, (Hkey, Va, HandleOut)) -> Result<Reply, End>)]
pub(super) fn reg_create_key_a(ctx: &mut Ctx<'_, '_, Advapi32>, args: (Hkey, Va, HandleOut)) -> Result<Reply, End> {
    create_key(ctx, "RegCreateKeyA", Chars::Ansi, args)
}

#[flux_rs::spec(fn(&mut Ctx<Advapi32>, (Hkey, Va, HandleOut)) -> Result<Reply, End>)]
pub(super) fn reg_create_key_w(ctx: &mut Ctx<'_, '_, Advapi32>, args: (Hkey, Va, HandleOut)) -> Result<Reply, End> {
    create_key(ctx, "RegCreateKeyW", Chars::Wide, args)
}
