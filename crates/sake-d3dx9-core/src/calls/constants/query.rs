//! ID3DXConstantTable の定数の形とハンドルの問い合わせ。

use sake_core::end::Broken;
use sake_num::{Absent, OrAbsent, len32};
use sake_winapi::args::{ComObject, Index};
use sake_winapi::guest::{Guest, Va};
use sake_winapi::step::{Answer, Halt};

use super::{INVALIDCALL, Read, S_OK, Tables, opened};
use crate::address::Stride;
use crate::calls::refused;
use crate::cases::D3dx9Case;
use crate::constants::{self as rules, Handles};

/// 名前の長さの上限。
const LONGEST: usize = 1 << 16;
/// GetSamplerIndex がサンプラーでない定数に返す値。
const NO_SAMPLER: u32 = u32::MAX;

/// ゲストの番地 `text` の名前を読む。
fn label(guest: &mut Guest<'_>, text: Va) -> Result<Vec<u8>, Halt> {
    Ok(guest.c_string(text, LONGEST)?.absent(Absent::NotFound, Vec::new()))
}

/// ハンドルか名前の文字列 `handle` の定数。NULL とどれでもない値は `None`。
pub(super) fn resolved(guest: &mut Guest<'_>, read: &Read, handle: Va) -> Result<Option<usize>, Halt> {
    if handle.get() == 0 {
        return Ok(None);
    }
    if let Some(number) = (Handles { first: read.at.handles, count: read.at.count }).number(handle.get()) {
        return Ok(Some(number));
    }
    let path = label(guest, handle)?;
    searched(read, None, &path)
}

/// 名前の道筋で引く。
fn searched(read: &Read, parent: Option<usize>, path: &[u8]) -> Result<Option<usize>, Halt> {
    read.table.find(&read.body, parent, path).map_err(|_| refused(D3dx9Case::UnmeasuredConstantName))
}

/// 定数 `number` のハンドルを返す答え。無ければ NULL。
fn handle_of(read: &Read, number: Option<usize>) -> Result<Answer, Halt> {
    let Some(number) = number else { return Ok(Answer::new(0)) };
    let number = len32(number).ok_or(Halt::Broken(Broken::State("定数の番号")))?;
    Stride { base: read.at.handles, step: 1 }.checked(number).map(Answer::new).ok_or(Halt::Broken(Broken::State("定数のハンドル")))
}

/// ID3DXConstantTable::GetDesc。
///
/// # 契約
/// - 拒む: 表でないポインタなら止まる。書けない出力先は access violation
/// - 後: NULL の出力先は D3DERR_INVALIDCALL。他は作った道具の名前、版、定数の数を書いて S_OK @test(super::tests::the_descriptions_follow_the_table)
pub fn constant_table_desc(mut state: Tables<'_>, (this, out): (ComObject, Va)) -> Result<Answer, Halt> {
    let read = opened(&mut state, this)?;
    if out.get() == 0 {
        return Ok(Answer::new(INVALIDCALL));
    }
    let creator = Stride { base: read.at.buffer, step: 1 }.at(read.table.creator);
    let count = len32(read.table.top.len()).ok_or(Halt::Broken(Broken::State("定数の数")))?;
    state.guest.answer_words(out, &[creator, read.table.version, count])
}

/// ID3DXConstantTable::GetConstantDesc。配列も一つの定数として一つ書く。
///
/// # 契約
/// - 拒む: 表でないポインタなら止まる。読めない名前と書けない出力先は access violation
/// - 後: 定数でないハンドルは何も書かず D3DERR_INVALIDCALL。他は D3DXCONSTANT_DESC と個数 1 を、NULL でない出力先に書いて S_OK @test(super::tests::the_descriptions_follow_the_table)
/// - 失敗: 変えうる state — 説明を書いた後で止まる
pub fn constant_desc(mut state: Tables<'_>, (this, handle, out, count): (ComObject, Va, Va, Va)) -> Result<Answer, Halt> {
    let read = opened(&mut state, this)?;
    let number = resolved(&mut state.guest, &read, handle)?;
    let Some(constant) = number.and_then(|number| read.table.constants.get(number)) else { return Ok(Answer::new(INVALIDCALL)) };
    if out.get() != 0 {
        state.guest.write_words(out, &constant.described(read.at.buffer))?;
    }
    if count.get() != 0 {
        state.guest.write(count, &1_u32.to_le_bytes())?;
    }
    Ok(Answer::new(S_OK))
}

/// ID3DXConstantTable::GetSamplerIndex。
///
/// # 契約
/// - 拒む: 表でないポインタなら止まる。読めない名前は access violation
/// - 後: サンプラーの定数は初めのレジスタ、他と定数でないハンドルは -1 @test(super::tests::the_descriptions_follow_the_table)
pub fn constant_sampler_index(mut state: Tables<'_>, (this, handle): (ComObject, Va)) -> Result<Answer, Halt> {
    let read = opened(&mut state, this)?;
    let number = resolved(&mut state.guest, &read, handle)?;
    let sampler = number.and_then(|number| read.table.constants.get(number)).filter(|constant| constant.set == rules::SAMPLER_SET);
    Ok(Answer::new(sampler.map(|constant| constant.index).absent(Absent::NotFound, NO_SAMPLER)))
}

/// ID3DXConstantTable::GetConstant。
///
/// # 契約
/// - 拒む: 表でないポインタなら止まる。読めない名前は access violation
/// - 後: NULL の親は表の定数、他は構造体の欄。無ければ NULL @test(super::tests::handles_name_the_constants)
pub fn constant_handle(mut state: Tables<'_>, (this, parent, number): (ComObject, Va, Index)) -> Result<Answer, Halt> {
    let read = opened(&mut state, this)?;
    let child = match resolved(&mut state.guest, &read, parent)? {
        Some(parent) => read.table.child(Some(parent), number.0),
        None if parent.get() == 0 => read.table.child(None, number.0),
        None => None,
    };
    handle_of(&read, child)
}

/// ID3DXConstantTable::GetConstantByName。
///
/// # 契約
/// - 拒む: 表でないポインタなら止まる。読めない名前 (NULL を含む) は access violation
/// - 後: 親 (NULL は表) から名前の道筋で引いた定数。無ければ NULL @test(super::tests::handles_name_the_constants)
pub fn constant_by_name(mut state: Tables<'_>, (this, parent, name): (ComObject, Va, Va)) -> Result<Answer, Halt> {
    let read = opened(&mut state, this)?;
    let from = match resolved(&mut state.guest, &read, parent)? {
        Some(parent) => Some(Some(parent)),
        None => (parent.get() == 0).then_some(None),
    };
    let path = label(&mut state.guest, name)?;
    let child = match from {
        Some(from) => searched(&read, from, &path)?,
        None => None,
    };
    handle_of(&read, child)
}

/// ID3DXConstantTable::GetConstantElement。
///
/// # 契約
/// - 拒む: 表でないポインタなら止まる。読めない名前は access violation
/// - 後: 配列の要素。配列でない定数の 0 番目はそれ自身。無ければ NULL @test(super::tests::handles_name_the_constants)
pub fn constant_element(mut state: Tables<'_>, (this, handle, number): (ComObject, Va, Index)) -> Result<Answer, Halt> {
    let read = opened(&mut state, this)?;
    let item = resolved(&mut state.guest, &read, handle)?.and_then(|at| read.table.item(at, number.0));
    handle_of(&read, item)
}
