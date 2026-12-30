//! D3DXGetShaderConstantTable と ID3DXConstantTable。定数の表の読み方と引き方は [`crate::constants`] にある。
//!
//! 表は本体 (`CTAB` の後ろ) の写しをゲストのヒープに持ち、呼ばれるたびに読み直す。ハンドルは表ごとに取ったブロックの中の番地で、
//! 他の値は名前の文字列として引く (guest/d3dxconst.golden)。

use sake_core::end::Broken;
use sake_num::{host_len, len32};
use sake_save::Save;
use sake_winapi::args::ComObject;
use sake_winapi::guest::{Guest, Va};
use sake_winapi::invoke::Returned;
use sake_winapi::step::{Answer, Halt, Operation, Step};

use super::counted::{Counted, Table};
use super::shader::load;
use super::{Face, Need, refused};
use crate::cases::D3dx9Case;
use crate::constants::{self as rules, Refusal};
use crate::shader::{self, Refusal as Unread};

mod query;
mod set;
#[cfg(test)]
mod tests;

pub use query::*;
pub use set::*;

/// S_OK。
const S_OK: u32 = 0;
/// D3DERR_INVALIDCALL。
const INVALIDCALL: u32 = 0x8876_086C;
/// D3DXERR_INVALIDDATA。
const INVALIDDATA: u32 = 0x8876_0B59;
/// E_NOINTERFACE。
const E_NOINTERFACE: u32 = 0x8000_4002;
/// IID_IUnknown。
const IID_UNKNOWN: [u8; 16] = sake_num::guid(0x00000000_0000_0000_C000_000000000046);
/// IID_ID3DXConstantTable。
const IID_TABLE: [u8; 16] = sake_num::guid(0xAB3C758F_093E_4356_B762_4DB18F1B3A01);

/// 一つの定数の表。
#[derive(Clone, Copy, Debug, Save)]
pub struct ConstantTable {
    /// 本体の写しを置いたブロック。
    buffer: u32,
    /// 本体のバイト数。
    size: u32,
    /// ハンドルの番地を取るブロック。
    handles: u32,
    /// ハンドルを持つ定数の数。
    count: u32,
}

impl Counted for ConstantTable {
    const FOREIGN: D3dx9Case = D3dx9Case::NotConstantTable;
}

/// 定数の表の区画の表。
pub type ConstantTables = Table<ConstantTable>;

/// 定数の表の方法の借りる状態。
pub struct Tables<'a> {
    /// ゲストのメモリ。
    pub guest: Guest<'a>,
    /// 定数の表の区画の表。
    pub tables: &'a mut ConstantTables,
}

/// 読み直した表。
struct Read {
    at: ConstantTable,
    body: Vec<u8>,
    table: rules::Table,
}

/// `this` の表の本体を読み直す。
fn opened(state: &mut Tables<'_>, this: ComObject) -> Result<Read, Halt> {
    let at = state.tables.found(this)?;
    let body = state.guest.read_vec(Va::new(at.buffer), host_len(at.size))?;
    let table = rules::read(&body).map_err(|_| refused(D3dx9Case::UnmeasuredShader))?;
    Ok(Read { at, body, table })
}

/// D3DXGetShaderConstantTable の続き。
#[derive(Clone, Debug, Save)]
pub enum Getting {
    /// 本体の写しのブロックを取る。
    Buffer {
        /// 出力先。
        out: Va,
        /// 本体。
        body: Vec<u8>,
        /// ハンドルを持つ定数の数。
        count: u32,
    },
    /// ハンドルのブロックを取る。
    Handles {
        /// 出力先。
        out: Va,
        /// 本体。
        body: Vec<u8>,
        /// 本体のブロック。
        buffer: u32,
        /// ハンドルを持つ定数の数。
        count: u32,
    },
    /// 区画を作る。
    Face {
        /// 出力先。
        out: Va,
        /// 作る表。
        table: ConstantTable,
    },
}

/// D3DXGetShaderConstantTable。
pub struct GetTable;

impl Operation for GetTable {
    type Args = (Va, Va);
    type State<'a> = Tables<'a>;
    type Ask = Need;
    type Next = Getting;

    /// # 契約
    /// - 拒む: 読めないコードと書けない出力先は access violation。読む数の上限を超える表なら止まる
    /// - 後: NULL の出力先は D3DERR_INVALIDCALL。他は出力先に NULL を書き、NULL のコードは D3DERR_INVALIDCALL、シェーダーでない版は S_OK、表の無いコードと壊れた表は D3DXERR_INVALIDDATA。読めた表は本体のブロックを頼む @test(tests::a_table_lives_from_creation_to_release)
    fn start(mut state: Tables<'_>, (code, out): (Va, Va)) -> Result<Step<Need, Getting>, Halt> {
        if out.get() == 0 {
            return Ok(Step::Done(Answer::new(INVALIDCALL)));
        }
        state.guest.write(out, &[0; 4])?;
        if code.get() == 0 {
            return Ok(Step::Done(Answer::new(INVALIDCALL)));
        }
        let words = load(&mut state.guest, code)?;
        let (at, size) = match shader::comment(&words, shader::CONSTANT_TABLE) {
            Ok(Some(found)) => found,
            Ok(None) => return Ok(Step::Done(Answer::new(INVALIDDATA))),
            Err(Unread::NotShader) => return Ok(Step::Done(Answer::new(S_OK))),
            Err(Unread::Unmeasured) => return Err(refused(D3dx9Case::UnmeasuredShader)),
        };
        let skip = host_len(at);
        let body: Vec<u8> = words.iter().flat_map(|word| word.to_le_bytes()).skip(skip).take(host_len(size)).collect();
        let parsed = match rules::read(&body) {
            Ok(parsed) => parsed,
            Err(Refusal::Broken) => return Ok(Step::Done(Answer::new(INVALIDDATA))),
            Err(Refusal::TooLarge) => return Err(refused(D3dx9Case::UnmeasuredShader)),
        };
        let count = len32(parsed.constants.len()).ok_or(Halt::Broken(Broken::State("定数の数")))?;
        Ok(Step::Ask(Need::Take(size), Getting::Buffer { out, body, count }))
    }

    /// # 契約
    /// - 拒む: ブロックか出力先に書けなければ access violation
    /// - 後: 本体を写した新しい ID3DXConstantTable を出力先に書いて S_OK @test(tests::a_table_lives_from_creation_to_release)
    fn resume(mut state: Tables<'_>, next: Getting, answered: Returned) -> Result<Step<Need, Getting>, Halt> {
        let reply = answered.value;
        Ok(match next {
            Getting::Buffer { out, body, count } => Step::Ask(Need::Take(count), Getting::Handles { out, body, buffer: reply, count }),
            Getting::Handles { out, body, buffer, count } => {
                state.guest.write(Va::new(buffer), &body)?;
                let size = len32(body.len()).ok_or(Halt::Broken(Broken::State("定数の表の本体の長さ")))?;
                let table = ConstantTable { buffer, size, handles: reply, count };
                Step::Ask(Need::Face(Face::ConstantTable), Getting::Face { out, table })
            }
            Getting::Face { out, table } => {
                state.tables.insert(reply, table);
                state.guest.write(out, &reply.to_le_bytes())?;
                Step::Done(Answer::new(S_OK))
            }
        })
    }
}

/// ID3DXConstantTable::QueryInterface。
///
/// # 契約
/// - 拒む: 表でないポインタなら止まる。IID を読めないか出力先に書けなければ access violation
/// - 後: IUnknown と ID3DXConstantTable は参照を一つ増やし、同じポインタを書いて S_OK。他は NULL を書いて E_NOINTERFACE @test(tests::a_table_lives_from_creation_to_release)
pub fn query_constant_table(mut state: Tables<'_>, (this, iid, out): (ComObject, Va, Va)) -> Result<Answer, Halt> {
    state.tables.found(this)?;
    let wanted: [u8; 16] = state.guest.read(iid)?;
    let known = wanted == IID_UNKNOWN || wanted == IID_TABLE;
    if known {
        state.tables.add(this)?;
    }
    state.guest.write(out, &if known { this.0 } else { 0 }.to_le_bytes())?;
    Ok(Answer::new(if known { S_OK } else { E_NOINTERFACE }))
}

/// ID3DXConstantTable::AddRef。
///
/// # 契約
/// - 拒む: 表でないポインタなら止まる
/// - 後: 参照を一つ増やし、増やした後の数 @test(tests::a_table_lives_from_creation_to_release)
pub fn add_constant_table_ref(state: Tables<'_>, (this,): (ComObject,)) -> Result<Answer, Halt> {
    state.tables.add(this).map(Answer::new)
}

/// Release の続き。
#[derive(Clone, Copy, Debug, Save)]
pub enum Dropping {
    /// 本体のブロックを返した。
    Buffer {
        /// ハンドルのブロック。
        handles: u32,
        /// 区画。
        face: u32,
    },
    /// ハンドルのブロックを返した。
    Handles(u32),
    /// 区画を返した。
    Face,
}

/// ID3DXConstantTable::Release。
pub struct ReleaseTable;

impl Operation for ReleaseTable {
    type Args = (ComObject,);
    type State<'a> = Tables<'a>;
    type Ask = Need;
    type Next = Dropping;

    /// # 契約
    /// - 拒む: 表でないポインタなら止まる
    /// - 後: 参照を一つ減らした残り。0 なら表を忘れてブロックと区画を返す @test(tests::a_table_lives_from_creation_to_release)
    fn start(state: Tables<'_>, (this,): (ComObject,)) -> Result<Step<Need, Dropping>, Halt> {
        Ok(match state.tables.release(this)? {
            (_, Some(table)) => Step::Ask(Need::Return(table.buffer), Dropping::Buffer { handles: table.handles, face: this.0 }),
            (left, None) => Step::Done(Answer::new(left)),
        })
    }

    /// # 契約
    /// - 後: 本体、ハンドル、区画の順に返して 0 @test(tests::a_table_lives_from_creation_to_release)
    fn resume(_: Tables<'_>, next: Dropping, _: Returned) -> Result<Step<Need, Dropping>, Halt> {
        Ok(match next {
            Dropping::Buffer { handles, face } => Step::Ask(Need::Return(handles), Dropping::Handles(face)),
            Dropping::Handles(face) => Step::Ask(Need::Discard(face), Dropping::Face),
            Dropping::Face => Step::Done(Answer::new(0)),
        })
    }
}

/// ID3DXConstantTable::GetBufferPointer。
///
/// # 契約
/// - 拒む: 表でないポインタなら止まる
/// - 後: 本体の写しの番地 @test(tests::a_table_lives_from_creation_to_release)
pub fn constant_buffer_pointer(state: Tables<'_>, (this,): (ComObject,)) -> Result<Answer, Halt> {
    state.tables.found(this).map(|table| Answer::new(table.buffer))
}

/// ID3DXConstantTable::GetBufferSize。
///
/// # 契約
/// - 拒む: 表でないポインタなら止まる
/// - 後: 本体のバイト数 @test(tests::a_table_lives_from_creation_to_release)
pub fn constant_buffer_size(state: Tables<'_>, (this,): (ComObject,)) -> Result<Answer, Halt> {
    state.tables.found(this).map(|table| Answer::new(table.size))
}
