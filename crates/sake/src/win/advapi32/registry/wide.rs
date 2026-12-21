//! UTF-16 の名前のレジストリの関数 (`RegOpenKeyExW`・`RegCreateKeyW`・`RegCreateKeyExW`・`RegQueryValueExW`・`RegSetValueExW`・
//! `RegDeleteKeyW`)。A 版と同じキーの木を使う。Windows 実機 (808、guest/regw.golden) で測った。

use super::answers::empty_name_handle;
use super::{Answer, Create, Data, INVALID_HANDLE, MAX_NAME, Opened, Query, REG_SZ, SUCCESS, Store, create_key, create_path, delete_key, hand_out, open_args, open_named, put, query_value, resolve, rights, store_value, terminated};
use crate::end::End;
use crate::guest::Va;
use crate::win::Reply;
use crate::win::abi::{self, Guest};
use crate::win::advapi32::Advapi32;
use crate::win::api::{Api, api, unsupported};
use crate::win::cases::Advapi32Case;
use crate::win::ctx::Ctx;

/// UTF-16 の名前のレジストリの関数。
pub static APIS: [Api; 6] = [
    api!(Advapi32, "RegCreateKeyExW", reg_create_key_ex_w),
    api!(Advapi32, "RegCreateKeyW", reg_create_key_w),
    api!(Advapi32, "RegDeleteKeyW", reg_delete_key_w),
    api!(Advapi32, "RegOpenKeyExW", reg_open_key_ex_w),
    api!(Advapi32, "RegQueryValueExW", reg_query_value_ex_w),
    api!(Advapi32, "RegSetValueExW", reg_set_value_ex_w),
];

/// ゲストの 0 で終わる W 版の名前 (NULL は空)。
///
/// # 契約
/// - 拒む: 読めない、255 単位を超える名前なら `End`
/// - 後: 名前の UTF-16 の単位 (NULL なら空) @test(sake::guests regw::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 読むために書き換えられる形で借りる。ゲストの状態は変えない
///
/// 篩型で絞らない: 番地や語はどの値でも (ゲストのメモリを読み書きするだけ)
#[flux_rs::spec(fn(&mut Ctx<Advapi32>, &str, u32) -> Result<Vec<u16>, End>)]
fn read_name(ctx: &mut Ctx<'_, '_, Advapi32>, api: &'static str, addr: u32) -> Result<Vec<u16>, End> {
    if addr == 0 {
        return Ok(Vec::new());
    }
    let name = abi::read_wide(ctx.process(), ctx.env(), Va::new(addr), MAX_NAME.saturating_add(1)).or_unsupported(api, Advapi32Case::UnreadableName)?;
    Ok(name.ok_or(unsupported(api, Advapi32Case::NameOver255))?.into_units())
}

/// # 契約
/// - 拒む: 0 でない options、WOW64 の見え方を選ぶ access、[`resolve`]・[`super::walk`] の拒む名前なら `End`
/// - 後: 名前の先のキーを `access` の権利で開いて `*result` にハンドルを書き 0。空か NULL の名前は、予め決まったキーならそのハンドルをそのまま、開いたキーなら同じキーの新しいハンドルを書く (open.root.null・open.empty・open.null)。無ければ `*result` を NULL にして ERROR_FILE_NOT_FOUND、キーでないハンドルは `*result` を NULL にして ERROR_INVALID_HANDLE @test(sake::guests regw::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — ハンドルを作った後で書けずに止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Advapi32>, (u32, u32, u32, u32, u32)) -> Result<Reply, End>)]
fn reg_open_key_ex_w(ctx: &mut Ctx<'_, '_, Advapi32>, (key, name, options, access, result): (u32, u32, u32, u32, u32)) -> Result<Reply, End> {
    const API: &str = "RegOpenKeyExW";
    open_args(API, options, access)?;
    let name = read_name(ctx, API, name)?;
    let Some(Opened { id: from, .. }) = resolve(ctx, API, key)? else {
        put(ctx, API, result, 0)?;
        return Ok(Reply::Return(INVALID_HANDLE));
    };
    if let Some(same) = empty_name_handle(key).filter(|_| name.is_empty()) {
        put(ctx, API, result, same)?;
        return Ok(Reply::Return(SUCCESS));
    }
    open_named(ctx, API, from, &name, access, result)
}

/// `RegCreateKeyW(キー, 名前, 受け取り先)`。
///
/// # 契約
/// - 拒む: 開いたキーの空の名前、キーでないハンドル (どちらも Windows で測っていない)、[`resolve`]・[`create_path`] の拒む名前なら `End`
/// - 後: 名前の先のキーを (無ければ途中も) 作って全ての権利で開き、`*result` にハンドルを書いて 0。空か NULL の名前は予め決まったキーのハンドルをそのまま書く (create.empty) @test(sake::guests regw::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 作った後で書けずに止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Advapi32>, (u32, u32, u32)) -> Result<Reply, End>)]
fn reg_create_key_w(ctx: &mut Ctx<'_, '_, Advapi32>, (key, name, result): (u32, u32, u32)) -> Result<Reply, End> {
    const API: &str = "RegCreateKeyW";
    let name = read_name(ctx, API, name)?;
    let Some(Opened { id: from, .. }) = resolve(ctx, API, key)? else { return Err(unsupported(API, Advapi32Case::CreateUnderNoKey)) };
    if name.is_empty() {
        let Some(same) = empty_name_handle(key) else { return Err(unsupported(API, Advapi32Case::OpenedKeyEmptyName)) };
        put(ctx, API, result, same)?;
        return Ok(Reply::Return(SUCCESS));
    }
    let (at, _) = create_path(&mut ctx.dll_mut().registry, API, from, &name)?;
    hand_out(ctx, API, at, rights::MAXIMUM_ALLOWED, result)?;
    Ok(Reply::Return(SUCCESS))
}

/// # 契約
/// - 拒む: [`create_key`] の拒む引数、読めない名前なら `End`
/// - 後: [`create_key`] の答え @test(sake::guests regw::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 作った後で書けずに止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Advapi32>, (u32, u32, u32, u32, u32, u32, u32, u32, u32)) -> Result<Reply, End>)]
fn reg_create_key_ex_w(ctx: &mut Ctx<'_, '_, Advapi32>, (key, name, reserved, class, options, access, security, result, disposition): (u32, u32, u32, u32, u32, u32, u32, u32, u32)) -> Result<Reply, End> {
    const API: &str = "RegCreateKeyExW";
    let classed = !read_name(ctx, API, class)?.is_empty();
    let name = read_name(ctx, API, name)?;
    create_key(ctx, API, &Create { key, name, reserved, classed, options, access, security, result, disposition })
}

/// W 版で読む値の種類と中身。
///
/// # 契約
/// - 後: 種類と中身 (REG_SZ は 0 で終わらせた UTF-16)。前に書くものは無い @test(sake::guests regw::the_default_host_matches_windows)
fn answer_of(_api: &'static str, data: &Data) -> Result<Answer, End> {
    Ok(match data {
        Data::Text(units) => Answer { kind: REG_SZ, bytes: terminated(units), under: None },
        Data::Bytes(code, bytes) => Answer { kind: *code, bytes: bytes.clone(), under: None },
    })
}

/// # 契約
/// - 拒む: [`query_value`] の拒む引数、読めない名前なら `End`
/// - 後: [`query_value`] の答え (REG_SZ は 0 で終わる UTF-16、0 で終わらない値にも 0 を足す) @test(sake::guests regw::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Advapi32>, (u32, u32, u32, u32, u32, u32)) -> Result<Reply, End>)]
fn reg_query_value_ex_w(ctx: &mut Ctx<'_, '_, Advapi32>, (key, name, reserved, kind, data, size): (u32, u32, u32, u32, u32, u32)) -> Result<Reply, End> {
    const API: &str = "RegQueryValueExW";
    let name = read_name(ctx, API, name)?;
    query_value(ctx, API, &Query { key, name, reserved, kind, data, size }, answer_of)
}

/// W 版で書く REG_SZ の単位。
///
/// # 契約
/// - 拒む: 奇数のバイトの文字列 (Windows で測っていない) なら `End`
/// - 後: 2 バイトずつの単位 (終わりの 0 も含めたまま) @test(sake::guests regw::the_default_host_matches_windows)
///
/// 篩型で絞らない: 切れ端はどの長さでも (読み書きするだけ)
#[flux_rs::spec(fn(&str, &[u8]) -> Result<Vec<u16>, End>)]
fn text_of(api: &'static str, bytes: &[u8]) -> Result<Vec<u16>, End> {
    let (pairs, odd) = bytes.as_chunks::<2>();
    if odd.is_empty() { Ok(pairs.iter().map(|pair| u16::from_le_bytes(*pair)).collect()) } else { Err(unsupported(api, Advapi32Case::OddStringBytes)) }
}

/// # 契約
/// - 拒む: [`store_value`] の拒む引数、奇数のバイトの文字列、読めない名前なら `End`
/// - 後: [`store_value`] の答え。REG_SZ は `size` バイトの UTF-16 をそのまま持つ @test(sake::guests regw::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 読むために書き換えられる形で借りる。ゲストの状態とレジストリは変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Advapi32>, (u32, u32, u32, u32, u32, u32)) -> Result<Reply, End>)]
fn reg_set_value_ex_w(ctx: &mut Ctx<'_, '_, Advapi32>, (key, name, reserved, kind, data, size): (u32, u32, u32, u32, u32, u32)) -> Result<Reply, End> {
    const API: &str = "RegSetValueExW";
    let name = read_name(ctx, API, name)?;
    store_value(ctx, API, Store { key, name, reserved, kind, data, size }, text_of)
}

/// # 契約
/// - 拒む: [`delete_key`] の拒む名前、読めない名前なら `End`
/// - 後: [`delete_key`] の答え @test(sake::guests regw::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 読むために書き換えられる形で借りる。ゲストの状態とレジストリは変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Advapi32>, (u32, u32)) -> Result<Reply, End>)]
fn reg_delete_key_w(ctx: &mut Ctx<'_, '_, Advapi32>, (key, name): (u32, u32)) -> Result<Reply, End> {
    const API: &str = "RegDeleteKeyW";
    let name = read_name(ctx, API, name)?;
    delete_key(ctx, API, key, &name)
}
