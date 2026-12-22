//! レジストリの値の関数 (advapi32 の `RegQueryValueExA`・`RegQueryValueExW`・`RegSetValueExA`・`RegSetValueExW`・`RegEnumValueA`・
//! `RegDeleteValueA`)。規則は [`super`] の頭にある。

use super::answers::value_listing;
use super::hive::{Data, Value};
use super::{ACCESS_DENIED, FILE_NOT_FOUND, INVALID_HANDLE, MORE_DATA, Opened, SUCCESS, known_key, len32, put, put_bytes, read_arg, read_name};
use crate::end::End;
use crate::guest::Va;
use crate::win::abi::{self, Guest};
use crate::win::advapi32::Advapi32;
use crate::win::api::{Api, api, unsupported};
use crate::win::cases::Advapi32Case;
use crate::win::ctx::Ctx;
use crate::win::kernel32::folders::Chars;
use crate::win::{Reply, state};

/// レジストリの値の関数。
pub static APIS: [Api; 6] = [
    api!(Advapi32, "RegEnumValueA", reg_enum_value_a),
    api!(Advapi32, "RegQueryValueExA", reg_query_value_ex_a),
    api!(Advapi32, "RegQueryValueExW", reg_query_value_ex_w),
    api!(Advapi32, "RegSetValueExA", reg_set_value_ex_a),
    api!(Advapi32, "RegSetValueExW", reg_set_value_ex_w),
    api!(Advapi32, "RegDeleteValueA", reg_delete_value_a),
];

/// REG_SZ
const REG_SZ: u32 = 1;
/// REG_BINARY
const REG_BINARY: u32 = 3;
/// REG_DWORD
const REG_DWORD: u32 = 4;

/// REG_SZ の値を A 版で読むときの ANSI のバイト (0 で終わっていなければ 0 を足す)。
///
/// # 契約
/// - 拒む: ASCII でない文字があれば `End`
/// - 後: 各単位を 1 バイトにした列 (終わりが 0 でなければ 0 を足す)
///
/// 篩型で絞らない: 切れ端はどの長さでも (読み書きするだけ)
#[flux_rs::spec(fn(&str, &[u16]) -> Result<Vec<u8>, End>)]
fn ansi_of(api: &'static str, units: &[u16]) -> Result<Vec<u8>, End> {
    let mut bytes = Vec::with_capacity(units.len().saturating_add(1));
    for unit in units {
        bytes.push(u8::try_from(*unit).ok().filter(u8::is_ascii).ok_or(unsupported(api, Advapi32Case::NonAsciiStringValue))?);
    }
    if bytes.last() != Some(&0) {
        bytes.push(0);
    }
    Ok(bytes)
}

/// 読む値。
struct Answer {
    /// 値の種類 (REG_*)。
    kind: u32,
    /// 答える中身 (REG_SZ は 0 で終わる、A 版は ANSI、W 版は UTF-16)。
    bytes: Vec<u8>,
    /// 入れ物に入るなら `bytes` の前に同じ場所へ書くもの (A 版の REG_SZ の、0 で終わらせた UTF-16 のバイト)。
    under: Option<Vec<u8>>,
}

/// REG_SZ の UTF-16 のバイト (0 で終わっていなければ 0 を足す)。
///
/// # 契約
/// - 後: 単位の並びのバイト (終わりが 0 でなければ 0 を足す) @test(sake::guests regw::the_default_host_matches_windows)
///
/// 篩型で絞らない: 切れ端はどの長さでも (読み書きするだけ)
#[flux_rs::spec(fn(&[u16]) -> Vec<u8>)]
fn terminated(units: &[u16]) -> Vec<u8> {
    let mut bytes: Vec<u8> = crate::guest::le_bytes(units);
    if units.last() != Some(&0) {
        bytes.extend([0, 0]);
    }
    bytes
}

/// A 版か W 版で読む値の種類と中身。
///
/// # 契約
/// - 拒む: A 版で ASCII でない文字列の値なら `End`
/// - 後: 種類と、版の中身 (REG_SZ は 0 で終わらせた ANSI か UTF-16)、A 版の REG_SZ なら前に書く UTF-16 のバイト @test(sake::guests registry::the_default_host_matches_windows) @test(sake::guests regw::the_default_host_matches_windows)
fn answer_of(api: &'static str, chars: Chars, data: &Data) -> Result<Answer, End> {
    Ok(match (data, chars) {
        (Data::Text(units), Chars::Ansi) => Answer { kind: REG_SZ, bytes: ansi_of(api, units)?, under: Some(terminated(units)) },
        (Data::Text(units), Chars::Wide) => Answer { kind: REG_SZ, bytes: terminated(units), under: None },
        (Data::Bytes(code, bytes), Chars::Ansi | Chars::Wide) => Answer { kind: *code, bytes: bytes.clone(), under: None },
    })
}

/// 値を読む (RegQueryValueExA と RegQueryValueExW)。
///
/// # 契約
/// - 拒む: reserved、大きさの無い受け取り先、[`known_key`] の拒むキー、KEY_QUERY_VALUE の無いハンドル、[`answer_of`] の拒む値、読めない・書けない引数なら `End`
/// - 後: 無い値は `*type` を 0 にして ERROR_FILE_NOT_FOUND。ある値は `*type` を書き、受け取り先が NULL なら `*size` に大きさを書いて 0。大きさが足りなければ `*size` に大きさを書いて ERROR_MORE_DATA。足りれば中身 ([`Answer::under`] が入れ物に入るならその上に) を書き `*size` に大きさを書いて 0 @test(sake::guests registry::the_default_host_matches_windows) @test(sake::guests regw::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Advapi32>, &str, Chars, (u32, u32, u32, u32, u32, u32)) -> Result<Reply, End>)]
fn query_value(ctx: &mut Ctx<'_, '_, Advapi32>, api: &'static str, chars: Chars, (key, name, reserved, kind_out, data, size): (u32, u32, u32, u32, u32, u32)) -> Result<Reply, End> {
    if reserved != 0 {
        return Err(unsupported(api, Advapi32Case::Reserved));
    }
    if data != 0 && size == 0 {
        return Err(unsupported(api, Advapi32Case::SizelessOut));
    }
    let name = read_name(ctx, api, chars, name)?;
    let Some(Opened { id, rights }) = known_key(ctx, api, key)? else { return Ok(Reply::Return(INVALID_HANDLE)) };
    if !rights.query() {
        return Err(unsupported(api, Advapi32Case::UnmeasuredKeyRights));
    }
    let node = ctx.dll().registry.node(id).ok_or(state("レジストリのキー"))?;
    let Some(value) = node.named(&name) else {
        put(ctx, api, kind_out, 0)?;
        return Ok(Reply::Return(FILE_NOT_FOUND));
    };
    let Answer { kind, bytes, under } = answer_of(api, chars, &value.data)?;
    put(ctx, api, kind_out, kind)?;
    let needed = len32(bytes.len())?;
    if size == 0 {
        return Ok(Reply::Return(SUCCESS));
    }
    if data == 0 {
        put(ctx, api, size, needed)?;
        return Ok(Reply::Return(SUCCESS));
    }
    let capacity = read_arg(ctx, api, size)?;
    if capacity < needed {
        put(ctx, api, size, needed)?;
        return Ok(Reply::Return(MORE_DATA));
    }
    if let Some(under) = under.filter(|under| len32(under.len()).is_ok_and(|len| len <= capacity)) {
        put_bytes(ctx, api, data, &under)?;
    }
    put_bytes(ctx, api, data, &bytes)?;
    put(ctx, api, size, needed)?;
    Ok(Reply::Return(SUCCESS))
}

/// # 契約
/// - 拒む: [`query_value`] の拒むもの
/// - 後: [`query_value`] の A 版の答え @test(sake::guests registry::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 読み書きの途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Advapi32>, (u32, u32, u32, u32, u32, u32)) -> Result<Reply, End>)]
fn reg_query_value_ex_a(ctx: &mut Ctx<'_, '_, Advapi32>, args: (u32, u32, u32, u32, u32, u32)) -> Result<Reply, End> {
    query_value(ctx, "RegQueryValueExA", Chars::Ansi, args)
}

/// # 契約
/// - 拒む: [`query_value`] の拒むもの
/// - 後: [`query_value`] の W 版の答え @test(sake::guests regw::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 読み書きの途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Advapi32>, (u32, u32, u32, u32, u32, u32)) -> Result<Reply, End>)]
fn reg_query_value_ex_w(ctx: &mut Ctx<'_, '_, Advapi32>, args: (u32, u32, u32, u32, u32, u32)) -> Result<Reply, End> {
    query_value(ctx, "RegQueryValueExW", Chars::Wide, args)
}

/// A 版で書く REG_SZ の UTF-16 の単位。
///
/// # 契約
/// - 拒む: ASCII でない文字列なら `End`
/// - 後: 各バイトの単位
///
/// 篩型で絞らない: 切れ端はどの長さでも (読み書きするだけ)
#[flux_rs::spec(fn(&str, &[u8]) -> Result<Vec<u16>, End>)]
fn ansi_text(api: &'static str, bytes: &[u8]) -> Result<Vec<u16>, End> {
    if bytes.is_ascii() { Ok(bytes.iter().map(|byte| u16::from(*byte)).collect()) } else { Err(unsupported(api, Advapi32Case::NonAsciiString)) }
}

/// W 版で書く REG_SZ の単位。
///
/// # 契約
/// - 拒む: 奇数のバイトの文字列 (Windows で測っていない) なら `End`
/// - 後: 2 バイトずつの単位 (終わりの 0 も含めたまま) @test(sake::guests regw::the_default_host_matches_windows)
///
/// 篩型で絞らない: 切れ端はどの長さでも (読み書きするだけ)
#[flux_rs::spec(fn(&str, &[u8]) -> Result<Vec<u16>, End>)]
fn wide_text(api: &'static str, bytes: &[u8]) -> Result<Vec<u16>, End> {
    let (pairs, odd) = bytes.as_chunks::<2>();
    if odd.is_empty() { Ok(pairs.iter().map(|pair| u16::from_le_bytes(*pair)).collect()) } else { Err(unsupported(api, Advapi32Case::OddStringBytes)) }
}

/// 書く値の中身。
///
/// # 契約
/// - 拒む: REG_SZ・REG_DWORD・REG_BINARY 以外の種類、4 バイトでない REG_DWORD、[`ansi_text`]・[`wide_text`] の拒む文字列なら `End`
/// - 後: 持つ形の中身
///
/// 篩型で絞らない: 切れ端はどの長さでも (読み書きするだけ)
#[flux_rs::spec(fn(&str, Chars, u32, Vec<u8>) -> Result<Data, End>)]
fn stored_of(api: &'static str, chars: Chars, kind: u32, bytes: Vec<u8>) -> Result<Data, End> {
    match kind {
        REG_SZ => match chars {
            Chars::Ansi => ansi_text(api, &bytes),
            Chars::Wide => wide_text(api, &bytes),
        }
        .map(Data::Text),
        REG_DWORD if bytes.len() != 4 => Err(unsupported(api, Advapi32Case::RegDwordNotFourBytes)),
        REG_DWORD | REG_BINARY => Ok(Data::Bytes(kind, bytes)),
        _ => Err(unsupported(api, Advapi32Case::OtherValueType)),
    }
}

/// 値を書く (RegSetValueExA と RegSetValueExW)。
///
/// # 契約
/// - 拒む: reserved、[`stored_of`] の拒む値、[`known_key`] の拒むキー、読めない引数なら `End`
/// - 後: 値を (同じ名前があれば置き換えて) 書いて 0。KEY_SET_VALUE の無いハンドルは何も書かずに ERROR_ACCESS_DENIED (guest/regw.golden の set.readonly)、キーでないハンドルは ERROR_INVALID_HANDLE @test(sake::guests registry::the_default_host_matches_windows) @test(sake::guests regw::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 読むために書き換えられる形で借りる。ゲストの状態とレジストリは変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Advapi32>, &str, Chars, (u32, u32, u32, u32, u32, u32)) -> Result<Reply, End>)]
fn store_value(ctx: &mut Ctx<'_, '_, Advapi32>, api: &'static str, chars: Chars, (key, name, reserved, kind, data, size): (u32, u32, u32, u32, u32, u32)) -> Result<Reply, End> {
    if reserved != 0 {
        return Err(unsupported(api, Advapi32Case::Reserved));
    }
    let name = read_name(ctx, api, chars, name)?;
    let mut bytes = vec![0u8; usize::try_from(size).map_err(|_| state("値の長さ"))?];
    abi::read_into(ctx.process(), ctx.env(), Va::new(data), &mut bytes).or_fault()?.map_err(|_| unsupported(api, Advapi32Case::UnreadableArgs))?;
    let stored = stored_of(api, chars, kind, bytes)?;
    let Some(Opened { id, rights }) = known_key(ctx, api, key)? else { return Ok(Reply::Return(INVALID_HANDLE)) };
    if !rights.set() {
        return Ok(Reply::Return(ACCESS_DENIED));
    }
    let node = ctx.dll_mut().registry.node_mut(id).ok_or(state("レジストリのキー"))?;
    match node.value_index(&name) {
        Some(index) => {
            if let Some(value) = node.values.get_mut(index) {
                value.data = stored;
            }
        }
        None => node.values.push(Value { name, data: stored }),
    }
    Ok(Reply::Return(SUCCESS))
}

/// # 契約
/// - 拒む: [`store_value`] の拒むもの
/// - 後: [`store_value`] の A 版の答え @test(sake::guests registry::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 読み書きの途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Advapi32>, (u32, u32, u32, u32, u32, u32)) -> Result<Reply, End>)]
fn reg_set_value_ex_a(ctx: &mut Ctx<'_, '_, Advapi32>, args: (u32, u32, u32, u32, u32, u32)) -> Result<Reply, End> {
    store_value(ctx, "RegSetValueExA", Chars::Ansi, args)
}

/// # 契約
/// - 拒む: [`store_value`] の拒むもの
/// - 後: [`store_value`] の W 版の答え @test(sake::guests regw::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 読み書きの途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Advapi32>, (u32, u32, u32, u32, u32, u32)) -> Result<Reply, End>)]
fn reg_set_value_ex_w(ctx: &mut Ctx<'_, '_, Advapi32>, args: (u32, u32, u32, u32, u32, u32)) -> Result<Reply, End> {
    store_value(ctx, "RegSetValueExW", Chars::Wide, args)
}

/// # 契約
/// - 拒む: reserved、[`known_key`] の拒むキー、KEY_QUERY_VALUE の無いハンドル、値のあるキー (値の並びを Windows で測っていない) なら `End`
/// - 後: 値の無いキーは ERROR_NO_MORE_ITEMS で何も書かない (guest/regopen.golden の d3d.values_end)。キーでないハンドルは ERROR_INVALID_HANDLE @test(sake::guests regopen::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 初めて引いた予め決まったキーの木を作った後で止まる (ゲストから見える状態は変えない)
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Advapi32>, (u32, u32, u32, u32, u32, u32, u32, u32)) -> Result<Reply, End>)]
fn reg_enum_value_a(ctx: &mut Ctx<'_, '_, Advapi32>, (key, _index, _name, _len, reserved, _kind, _data, _size): (u32, u32, u32, u32, u32, u32, u32, u32)) -> Result<Reply, End> {
    const API: &str = "RegEnumValueA";
    if reserved != 0 {
        return Err(unsupported(API, Advapi32Case::Reserved));
    }
    let Some(Opened { id, rights }) = known_key(ctx, API, key)? else { return Ok(Reply::Return(INVALID_HANDLE)) };
    if !rights.query() {
        return Err(unsupported(API, Advapi32Case::UnmeasuredKeyRights));
    }
    let values = ctx.dll().registry.node(id).ok_or(state("レジストリのキー"))?.values.len();
    value_listing(values).map(Reply::Return).ok_or(unsupported(API, Advapi32Case::UnmeasuredValueOrder))
}

/// # 契約
/// - 拒む: [`known_key`] の拒むキー、KEY_SET_VALUE の無いハンドル (Windows で測っていない)、読めない名前なら `End`
/// - 後: 値が無ければ ERROR_FILE_NOT_FOUND、あれば消して 0 @test(sake::guests registry::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 読むために書き換えられる形で借りる。ゲストの状態とレジストリは変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Advapi32>, (u32, u32)) -> Result<Reply, End>)]
fn reg_delete_value_a(ctx: &mut Ctx<'_, '_, Advapi32>, (key, name): (u32, u32)) -> Result<Reply, End> {
    const API: &str = "RegDeleteValueA";
    let name = read_name(ctx, API, Chars::Ansi, name)?;
    let Some(Opened { id, rights }) = known_key(ctx, API, key)? else { return Ok(Reply::Return(INVALID_HANDLE)) };
    if !rights.set() {
        return Err(unsupported(API, Advapi32Case::UnmeasuredKeyRights));
    }
    let node = ctx.dll_mut().registry.node_mut(id).ok_or(state("レジストリのキー"))?;
    let Some(index) = node.value_index(&name) else {
        return Ok(Reply::Return(FILE_NOT_FOUND));
    };
    node.values.remove(index);
    Ok(Reply::Return(SUCCESS))
}
