//! レジストリの値の関数 (advapi32 の `RegQueryValueExA`・`RegQueryValueExW`・`RegSetValueExA`・`RegSetValueExW`・`RegEnumValueA`・
//! `RegDeleteValueA`)。規則は [`super`] の頭にある。

use super::answers::{Answer, Delivery, Listing, answer_of, delivery, value_listing};
use super::tree::{Data, Known, Node, TextKind, Value};
use super::{ACCESS_DENIED, FILE_NOT_FOUND, INVALID_HANDLE, MORE_DATA, NO_MORE_ITEMS, Opened, SUCCESS, known_key, ansi_name, len32, put, put_bytes, read_arg, read_name, readable_key, resolve};
use sake::end::End;
use sake::guest::Va;
use sake::win::args::{Hkey, Index, Reserved, ValueType};
use sake::win::abi::{self, Guest};
use crate::Advapi32;
use sake::win::api::{Api, api, unsupported};
use crate::cases::Advapi32Case;
use sake::win::ctx::{Capacity, Ctx};
use sake::win::kernel32::folders::Chars;
use sake::win::{Reply, state};

/// レジストリの値の関数。
pub static APIS: [Api; 7] = [
    api!(Advapi32, "RegEnumValueA", reg_enum_value_a),
    api!(Advapi32, "RegQueryValueExA", reg_query_value_ex_a),
    api!(Advapi32, "RegQueryValueExW", reg_query_value_ex_w),
    api!(Advapi32, "RegSetValueExA", reg_set_value_ex_a),
    api!(Advapi32, "RegSetValueExW", reg_set_value_ex_w),
    api!(Advapi32, "RegDeleteValueA", reg_delete_value_a),
    api!(Advapi32, "RegDeleteValueW", reg_delete_value_w),
];

/// REG_SZ
pub(super) const REG_SZ: u32 = 1;
/// REG_EXPAND_SZ
pub(super) const REG_EXPAND_SZ: u32 = 2;
/// REG_BINARY
const REG_BINARY: u32 = 3;
/// REG_DWORD
pub(super) const REG_DWORD: u32 = 4;

/// 値を読む (RegQueryValueExA と RegQueryValueExW)。
///
/// # 契約
/// - 拒む: reserved、大きさの無い受け取り先、[`resolve`] の拒むハンドル、値の全てを知らない (Windows の持つ) キーの測っていない値、KEY_QUERY_VALUE の無いハンドル、[`answer_of`] の拒む値、読めない・書けない引数なら `End`
/// - 後: 無い値は `*type` を 0 にして (受け取り先が NULL なら `*size` も 0 にして) ERROR_FILE_NOT_FOUND。ある値は `*type` を書き、受け取り先が NULL なら `*size` に大きさを書いて 0。大きさが足りなければ `*size` に大きさを書いて ERROR_MORE_DATA。足りれば中身 ([`Answer::under`] が入れ物に入るならその上に) を書き `*size` に大きさを書いて 0 @test(sake::guests registry::the_default_host_matches_windows) @test(sake::guests regw::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Advapi32>, &str, Chars, (Hkey, Va, Reserved, Va, Va, Va)) -> Result<Reply, End>)]
fn query_value(ctx: &mut Ctx<'_, '_, Advapi32>, api: &'static str, chars: Chars, (key, name, reserved, kind_out, data, size): (Hkey, Va, Reserved, Va, Va, Va)) -> Result<Reply, End> {
    if reserved.0 != 0 {
        return Err(unsupported(api, Advapi32Case::Reserved));
    }
    if data.get() != 0 && size.get() == 0 {
        return Err(unsupported(api, Advapi32Case::SizelessOut));
    }
    let name = read_name(ctx, api, chars, name)?;
    let Some(Opened { id, rights }) = resolve(ctx, api, key)? else { return Ok(Reply::Return(INVALID_HANDLE)) };
    if !rights.query() {
        return Err(unsupported(api, Advapi32Case::UnmeasuredKeyRights));
    }
    let node = ctx.dll().registry.node(id).ok_or(state("レジストリのキー"))?;
    let Some(value) = node.named(&name) else {
        // 値の全てを知らないキーの、測っていない値は無いとは答えない。
        if !node.known_absent(&name) {
            return Err(unsupported(api, Advapi32Case::WindowsKeyValuesAndOrder));
        }
        put(ctx, api, kind_out, 0)?;
        if data.get() == 0 {
            put(ctx, api, size, 0)?;
        }
        return Ok(Reply::Return(FILE_NOT_FOUND));
    };
    let Answer { kind, bytes, under } = answer_of(api, chars, &value.data)?;
    put(ctx, api, kind_out, kind)?;
    let needed = len32(bytes.len())?;
    let capacity = if data.get() == 0 { 0 } else { read_arg(ctx, api, size)? };
    match delivery(size.get(), data.get(), capacity, needed) {
        Delivery::Kind => return Ok(Reply::Return(SUCCESS)),
        Delivery::Size => {
            put(ctx, api, size, needed)?;
            return Ok(Reply::Return(SUCCESS));
        }
        Delivery::More => {
            put(ctx, api, size, needed)?;
            return Ok(Reply::Return(MORE_DATA));
        }
        Delivery::Contents => {}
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
#[flux_rs::spec(fn(&mut Ctx<Advapi32>, (Hkey, Va, Reserved, Va, Va, Va)) -> Result<Reply, End>)]
fn reg_query_value_ex_a(ctx: &mut Ctx<'_, '_, Advapi32>, args: (Hkey, Va, Reserved, Va, Va, Va)) -> Result<Reply, End> {
    query_value(ctx, "RegQueryValueExA", Chars::Ansi, args)
}

/// # 契約
/// - 拒む: [`query_value`] の拒むもの
/// - 後: [`query_value`] の W 版の答え @test(sake::guests regw::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 読み書きの途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Advapi32>, (Hkey, Va, Reserved, Va, Va, Va)) -> Result<Reply, End>)]
fn reg_query_value_ex_w(ctx: &mut Ctx<'_, '_, Advapi32>, args: (Hkey, Va, Reserved, Va, Va, Va)) -> Result<Reply, End> {
    query_value(ctx, "RegQueryValueExW", Chars::Wide, args)
}

/// A 版で書く REG_SZ の UTF-16 の単位。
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
fn wide_text(api: &'static str, bytes: &[u8]) -> Result<Vec<u16>, End> {
    let (pairs, odd) = bytes.as_chunks::<2>();
    if odd.is_empty() { Ok(pairs.iter().map(|pair| u16::from_le_bytes(*pair)).collect()) } else { Err(unsupported(api, Advapi32Case::OddStringBytes)) }
}

/// 書く値の中身。
fn stored_of(api: &'static str, chars: Chars, kind: u32, bytes: Vec<u8>) -> Result<Data, End> {
    match kind {
        REG_SZ => match chars {
            Chars::Ansi => ansi_text(api, &bytes),
            Chars::Wide => wide_text(api, &bytes),
        }
        .map(|units| Data::Text(TextKind::Plain, units)),
        REG_DWORD if bytes.len() != 4 => Err(unsupported(api, Advapi32Case::RegDwordNotFourBytes)),
        REG_DWORD | REG_BINARY => Ok(Data::Bytes(kind, bytes)),
        _ => Err(unsupported(api, Advapi32Case::OtherValueType)),
    }
}

/// 値を書く (RegSetValueExA と RegSetValueExW)。
///
/// 値を書き換えるキー。キーでないハンドルと KEY_SET_VALUE の無いハンドルは、内側の `Err` に答えを持つ。
#[flux_rs::spec(fn(&mut Ctx<Advapi32>, &str, Hkey) -> Result<Result<&mut Node, u32>, End>)]
fn writable<'c>(ctx: &'c mut Ctx<'_, '_, Advapi32>, api: &'static str, key: Hkey) -> Result<Result<&'c mut Node, u32>, End> {
    let Some(Opened { id, rights }) = known_key(ctx, api, key)? else { return Ok(Err(INVALID_HANDLE)) };
    if !rights.set() {
        return Ok(Err(ACCESS_DENIED));
    }
    Ok(Ok(ctx.dll_mut().registry.node_mut(id).ok_or(state("レジストリのキー"))?))
}

/// # 契約
/// - 拒む: reserved、[`stored_of`] の拒む値、[`known_key`] の拒むキー、読めない引数なら `End`
/// - 後: 値を (同じ名前があれば置き換えて) 書いて 0。KEY_SET_VALUE の無いハンドルは何も書かずに ERROR_ACCESS_DENIED (guest/regw.golden の set.readonly)、キーでないハンドルは ERROR_INVALID_HANDLE @test(sake::guests registry::the_default_host_matches_windows) @test(sake::guests regw::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 読むために書き換えられる形で借りる。ゲストの状態とレジストリは変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Advapi32>, &str, Chars, (Hkey, Va, Reserved, ValueType, Va, Capacity)) -> Result<Reply, End>)]
fn store_value(ctx: &mut Ctx<'_, '_, Advapi32>, api: &'static str, chars: Chars, (key, name, reserved, kind, data, size): (Hkey, Va, Reserved, ValueType, Va, Capacity)) -> Result<Reply, End> {
    if reserved.0 != 0 {
        return Err(unsupported(api, Advapi32Case::Reserved));
    }
    let name = read_name(ctx, api, chars, name)?;
    let bytes = abi::read_vec(ctx.process(), ctx.env(), data, usize::try_from(size.0).map_err(|_| state("値の長さ"))?).or_fault()?.map_err(|_| unsupported(api, Advapi32Case::UnreadableArgs))?;
    let stored = stored_of(api, chars, kind.0, bytes)?;
    let node = match writable(ctx, api, key)? {
        Ok(node) => node,
        Err(refused) => return Ok(Reply::Return(refused)),
    };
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
#[flux_rs::spec(fn(&mut Ctx<Advapi32>, (Hkey, Va, Reserved, ValueType, Va, Capacity)) -> Result<Reply, End>)]
fn reg_set_value_ex_a(ctx: &mut Ctx<'_, '_, Advapi32>, args: (Hkey, Va, Reserved, ValueType, Va, Capacity)) -> Result<Reply, End> {
    store_value(ctx, "RegSetValueExA", Chars::Ansi, args)
}

/// # 契約
/// - 拒む: [`store_value`] の拒むもの
/// - 後: [`store_value`] の W 版の答え @test(sake::guests regw::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 読み書きの途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Advapi32>, (Hkey, Va, Reserved, ValueType, Va, Capacity)) -> Result<Reply, End>)]
fn reg_set_value_ex_w(ctx: &mut Ctx<'_, '_, Advapi32>, args: (Hkey, Va, Reserved, ValueType, Va, Capacity)) -> Result<Reply, End> {
    store_value(ctx, "RegSetValueExW", Chars::Wide, args)
}

/// # 契約
/// - 拒む: reserved、[`readable_key`] の拒むキー、KEY_QUERY_VALUE の無いハンドル、並びを測っていない (ゲストの作った) 値のあるキー、名前か中身の入らない入れ物、ASCII でない文字列の値、読めない・書けない引数なら `End`
/// - 後: 値が無いか番号が値の数以上なら ERROR_NO_MORE_ITEMS で何も書かない (guest/regopen.golden の d3d.values_end)。あれば名前と 0、`*len` に名前の長さ、種類、中身 (RegQueryValueExA と同じ) とその大きさを書いて 0。キーでないハンドルは ERROR_INVALID_HANDLE @test(sake::guests regopen::the_default_host_matches_windows) @test(sake::guests wincurver::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Advapi32>, (Hkey, Index, Va, Va, Reserved, Va, Va, Va)) -> Result<Reply, End>)]
fn reg_enum_value_a(ctx: &mut Ctx<'_, '_, Advapi32>, (key, index, name, len, reserved, kind, data, size): (Hkey, Index, Va, Va, Reserved, Va, Va, Va)) -> Result<Reply, End> {
    const API: &str = "RegEnumValueA";
    if reserved.0 != 0 {
        return Err(unsupported(API, Advapi32Case::Reserved));
    }
    let Some(Opened { id, rights }) = readable_key(ctx, API, key)? else { return Ok(Reply::Return(INVALID_HANDLE)) };
    if !rights.query() {
        return Err(unsupported(API, Advapi32Case::UnmeasuredKeyRights));
    }
    let node = ctx.dll().registry.node(id).ok_or(state("レジストリのキー"))?;
    let ordered = node.known == Known::Values;
    match value_listing(len32(node.values.len())?, index.0, ordered) {
        Listing::Value => {}
        Listing::End => return Ok(Reply::Return(NO_MORE_ITEMS)),
        Listing::Unordered => return Err(unsupported(API, Advapi32Case::UnmeasuredValueOrder)),
    }
    let value = node.values.get(usize::try_from(index.0).map_err(|_| state("値の番号"))?).ok_or(state("値の番号"))?;
    let Answer { kind: type_code, bytes, under } = answer_of(API, Chars::Ansi, &value.data)?;
    let mut text = ansi_name(API, &value.name)?;
    let length = len32(text.len())?;
    text.push(0);
    if name.get() == 0 || len.get() == 0 || data.get() == 0 || size.get() == 0 {
        return Err(unsupported(API, Advapi32Case::EnumValueReceivers));
    }
    let needed = len32(under.as_ref().map_or(bytes.len(), Vec::len))?;
    if read_arg(ctx, API, len)? <= length || read_arg(ctx, API, size)? < needed {
        return Err(unsupported(API, Advapi32Case::EnumValueReceivers));
    }
    put_bytes(ctx, API, name, &text)?;
    put(ctx, API, len, length)?;
    put(ctx, API, kind, type_code)?;
    if let Some(under) = under {
        put_bytes(ctx, API, data, &under)?;
    }
    put_bytes(ctx, API, data, &bytes)?;
    put(ctx, API, size, len32(bytes.len())?)?;
    Ok(Reply::Return(SUCCESS))
}

/// RegDeleteValueA と RegDeleteValueW。
#[flux_rs::spec(fn(&mut Ctx<Advapi32>, &str, Chars, (Hkey, Va)) -> Result<Reply, End>)]
fn delete_value(ctx: &mut Ctx<'_, '_, Advapi32>, api: &'static str, chars: Chars, (key, name): (Hkey, Va)) -> Result<Reply, End> {
    let name = read_name(ctx, api, chars, name)?;
    let node = match writable(ctx, api, key)? {
        Ok(node) => node,
        Err(refused) => return Ok(Reply::Return(refused)),
    };
    let Some(index) = node.value_index(&name) else {
        return Ok(Reply::Return(FILE_NOT_FOUND));
    };
    node.values.remove(index);
    Ok(Reply::Return(SUCCESS))
}

#[flux_rs::spec(fn(&mut Ctx<Advapi32>, (Hkey, Va)) -> Result<Reply, End>)]
fn reg_delete_value_a(ctx: &mut Ctx<'_, '_, Advapi32>, args: (Hkey, Va)) -> Result<Reply, End> {
    delete_value(ctx, "RegDeleteValueA", Chars::Ansi, args)
}

#[flux_rs::spec(fn(&mut Ctx<Advapi32>, (Hkey, Va)) -> Result<Reply, End>)]
fn reg_delete_value_w(ctx: &mut Ctx<'_, '_, Advapi32>, args: (Hkey, Va)) -> Result<Reply, End> {
    delete_value(ctx, "RegDeleteValueW", Chars::Wide, args)
}
