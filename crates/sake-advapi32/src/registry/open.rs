//! キーを開く関数 (RegOpenKeyA・RegOpenKeyExA と W 版)。

use sake::end::End;
use sake::guest::Va;
use sake::win::Reply;
use sake::win::api::unsupported;
use sake::win::args::{AccessMask, Hkey, Options};
use sake::win::ctx::Ctx;
use sake::win::handles::key::{KeyId, MAXIMUM_ALLOWED};
use sake::win::portable::HandleOut;
use sake_kernel32::folders::Chars;

use crate::Advapi32;
use crate::cases::Advapi32Case;

use super::{BAD_PATHNAME, FILE_NOT_FOUND, hand_out, INVALID_HANDLE, INVALID_PARAMETER, Opened, PREDEFINED_FIRST, put_handle, read_name, resolve, SUCCESS};
use super::answers::{empty_name_handle, View, view_of};
use super::names::{BACKSLASH, Spelling, walk};
use super::tree::Root;

/// 名前の先のキーを開いて `*result` にハンドルを書く (RegOpenKeyA・RegOpenKeyExA・RegOpenKeyExW の共通の後半)。
///
/// # 契約
/// - 拒む: [`walk`] の拒む名前、ハンドルの表が尽きた、書けない受け取り先なら `End`
/// - 後: キーがあれば `access` の権利の新しいハンドルを `*result` に書いて 0、無ければ `*result` を NULL にして ERROR_FILE_NOT_FOUND @test(sake::guests regopen::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — ハンドルを作った後で書けずに止まる
#[flux_rs::spec(fn(&mut Ctx<Advapi32>, &str, KeyId, &[u16], AccessMask, HandleOut) -> Result<Reply, End>)]
pub(super) fn open_named(ctx: &mut Ctx<'_, '_, Advapi32>, api: &'static str, from: KeyId, name: &[u16], access: AccessMask, result: HandleOut) -> Result<Reply, End> {
    if let Some(id) = walk(&ctx.dll().registry, api, from, name, Spelling::Open)? {
        hand_out(ctx, api, id, access, result)?;
        Ok(Reply::Return(SUCCESS))
    } else {
        put_handle(ctx, api, result, 0)?;
        Ok(Reply::Return(FILE_NOT_FOUND))
    }
}

/// 予め決まったキーを空の名前で開くか作るときの答え: そのハンドルをそのまま `*result` に書く。
///
/// # 契約
/// - 拒む: 書けない受け取り先なら `End`
/// - 後: 空の名前で、`key` が予め決まったキーなら、そのハンドルを `*result` に書いて 0。他は `None` で何もしない (guest/regw.golden の open.root.null・create.empty) @test(sake::guests regw::the_default_host_matches_windows) @test(sake::guests regopen::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Advapi32>, &str, Hkey, &[u16], HandleOut) -> Result<Option<Reply>, End>)]
pub(super) fn same_root(ctx: &mut Ctx<'_, '_, Advapi32>, api: &'static str, key: Hkey, name: &[u16], result: HandleOut) -> Result<Option<Reply>, End> {
    let Some(same) = empty_name_handle(key.0).filter(|_| name.is_empty()) else { return Ok(None) };
    put_handle(ctx, api, result, same)?;
    Ok(Some(Reply::Return(SUCCESS)))
}

/// RegOpenKeyExA と RegOpenKeyExW。
///
/// # 契約
/// - 拒む: 0 でない options、[`view_of`] の拒む WOW64 の見え方、A 版で空の名前で予め決まったキーを開く、W 版の先頭が `\` の名前 (どちらも Windows で測っていない)、[`resolve`]・[`walk`] の拒む名前なら `End`
/// - 後: 名前の先のキーを `access` の権利で開いて `*result` にハンドルを書き 0 (終わりの `\` と続いた `\\` は飛ばす。空か NULL の名前は、予め決まったキーならそのハンドルをそのまま、開いたキーなら同じキーの新しいハンドル)。無ければ `*result` を NULL にして ERROR_FILE_NOT_FOUND、キーでないハンドルは `*result` を NULL にして ERROR_INVALID_HANDLE、先頭が `\` の名前は `*result` を NULL にして ERROR_BAD_PATHNAME、KEY_WOW64_64KEY と KEY_WOW64_32KEY の両方は `*result` を NULL にして ERROR_INVALID_PARAMETER @test(sake::guests wincurver::the_default_host_matches_windows) @test(sake::guests registry::the_default_host_matches_windows) @test(sake::guests regslash::the_default_host_matches_windows) @test(sake::guests regw::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — ハンドルを作った後で書けずに止まる
#[flux_rs::spec(fn(&mut Ctx<Advapi32>, &str, Chars, (Hkey, Va, Options, AccessMask, HandleOut)) -> Result<Reply, End>)]
pub(super) fn open_key_ex(ctx: &mut Ctx<'_, '_, Advapi32>, api: &'static str, chars: Chars, (key, name, options, access, result): (Hkey, Va, Options, AccessMask, HandleOut)) -> Result<Reply, End> {
    if options.0 != 0 {
        return Err(unsupported(api, Advapi32Case::NonzeroOptions));
    }
    let Some(view) = view_of(key.0, access.0) else { return Err(unsupported(api, Advapi32Case::Wow64KeyView)) };
    let name = read_name(ctx, api, chars, name)?;
    if chars == Chars::Ansi && name.is_empty() && key.0 >= PREDEFINED_FIRST {
        return Err(unsupported(api, Advapi32Case::PredefinedKeyEmptyName));
    }
    let Some(Opened { id: from, .. }) = resolve(ctx, api, key)? else {
        put_handle(ctx, api, result, 0)?;
        return Ok(Reply::Return(INVALID_HANDLE));
    };
    if let Some(reply) = same_root(ctx, api, key, &name, result)? {
        return Ok(reply);
    }
    // 先頭の `\` は、`\` だけの名前も含めて ERROR_BAD_PATHNAME で受け取り先を NULL にする (最後のエラーは変えない。
    // guest/regslash.golden の lead_*・slash_only・two_slashes)。W 版は測っていないので `walk` が止める。
    if chars == Chars::Ansi && name.first() == Some(&BACKSLASH) {
        put_handle(ctx, api, result, 0)?;
        return Ok(Reply::Return(BAD_PATHNAME));
    }
    let from = match view {
        View::Own => from,
        View::Machine64 => ctx.dll_mut().registry.root(Root::Machine64),
        View::Machine32 => ctx.dll_mut().registry.root(Root::Machine),
        // 両方の印は受け取り先を NULL にして ERROR_INVALID_PARAMETER (最後のエラーは変えない。guest/wincurver.golden)。
        View::Both => {
            put_handle(ctx, api, result, 0)?;
            return Ok(Reply::Return(INVALID_PARAMETER));
        }
    };
    open_named(ctx, api, from, &name, access, result)
}

/// # 契約
/// - 拒む: [`open_key_ex`] の拒むもの
/// - 後: [`open_key_ex`] の A 版の答え @test(sake::guests registry::the_default_host_matches_windows) @test(sake::guests regslash::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — ハンドルを作った後で書けずに止まる
#[flux_rs::spec(fn(&mut Ctx<Advapi32>, (Hkey, Va, Options, AccessMask, HandleOut)) -> Result<Reply, End>)]
pub(super) fn reg_open_key_ex_a(ctx: &mut Ctx<'_, '_, Advapi32>, args: (Hkey, Va, Options, AccessMask, HandleOut)) -> Result<Reply, End> {
    open_key_ex(ctx, "RegOpenKeyExA", Chars::Ansi, args)
}

/// # 契約
/// - 拒む: [`open_key_ex`] の拒むもの
/// - 後: [`open_key_ex`] の W 版の答え @test(sake::guests regw::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — ハンドルを作った後で書けずに止まる
#[flux_rs::spec(fn(&mut Ctx<Advapi32>, (Hkey, Va, Options, AccessMask, HandleOut)) -> Result<Reply, End>)]
pub(super) fn reg_open_key_ex_w(ctx: &mut Ctx<'_, '_, Advapi32>, args: (Hkey, Va, Options, AccessMask, HandleOut)) -> Result<Reply, End> {
    open_key_ex(ctx, "RegOpenKeyExW", Chars::Wide, args)
}

/// RegOpenKeyA・RegCreateKeyA とその W 版の引数のキーと名前。キーでないハンドルは `*result` を NULL にして `None`。
#[flux_rs::spec(fn(&mut Ctx<Advapi32>, &str, Chars, (Hkey, Va, HandleOut)) -> Result<Option<(Opened, Vec<u16>)>, End>)]
pub(super) fn named_under(ctx: &mut Ctx<'_, '_, Advapi32>, api: &'static str, chars: Chars, (key, name, result): (Hkey, Va, HandleOut)) -> Result<Option<(Opened, Vec<u16>)>, End> {
    let name = read_name(ctx, api, chars, name)?;
    let Some(opened) = resolve(ctx, api, key)? else {
        put_handle(ctx, api, result, 0)?;
        return Ok(None);
    };
    Ok(Some((opened, name)))
}

/// RegOpenKeyA と RegOpenKeyW。空か NULL の名前は、渡されたハンドルをそのまま `*result` に書く。
#[flux_rs::spec(fn(&mut Ctx<Advapi32>, &str, Chars, (Hkey, Va, HandleOut)) -> Result<Reply, End>)]
pub(super) fn open_key(ctx: &mut Ctx<'_, '_, Advapi32>, api: &'static str, chars: Chars, (key, name, result): (Hkey, Va, HandleOut)) -> Result<Reply, End> {
    let Some((opened, name)) = named_under(ctx, api, chars, (key, name, result))? else { return Ok(Reply::Return(INVALID_HANDLE)) };
    if name.is_empty() {
        put_handle(ctx, api, result, key.0)?;
        return Ok(Reply::Return(SUCCESS));
    }
    open_named(ctx, api, opened.id, &name, AccessMask(MAXIMUM_ALLOWED), result)
}

#[flux_rs::spec(fn(&mut Ctx<Advapi32>, (Hkey, Va, HandleOut)) -> Result<Reply, End>)]
pub(super) fn reg_open_key_a(ctx: &mut Ctx<'_, '_, Advapi32>, args: (Hkey, Va, HandleOut)) -> Result<Reply, End> {
    open_key(ctx, "RegOpenKeyA", Chars::Ansi, args)
}

#[flux_rs::spec(fn(&mut Ctx<Advapi32>, (Hkey, Va, HandleOut)) -> Result<Reply, End>)]
pub(super) fn reg_open_key_w(ctx: &mut Ctx<'_, '_, Advapi32>, args: (Hkey, Va, HandleOut)) -> Result<Reply, End> {
    open_key(ctx, "RegOpenKeyW", Chars::Wide, args)
}
