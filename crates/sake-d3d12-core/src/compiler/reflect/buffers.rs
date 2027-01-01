//! 定数バッファと変数を尋ねる方法。

use sake_num::{Absent, OrAbsent as _, host_len};
use sake_shader::reflection::address;
use sake_shader::resources::{Slots, interface_slot};
use sake_winapi::args::{ComObject, Index};
use sake_winapi::guest::{Guest, Va};
use sake_winapi::step::{Answer, Halt};
use sake_winapi::word::Word;

use super::super::container::E_FAIL;
use super::layout::{self, Field};
use super::objects::{Lookup, Missing, named};
use super::queries::read_label;
use super::{Reflections, State};

/// 構造体 `fields` を `out` へ書いて S_OK を返す。無いもの (`None`) と NULL の出力先は E_FAIL。
///
/// # Errors
/// 書けない。
pub(crate) fn describe_piece(guest: &mut Guest<'_>, out: Va, word: Word, fields: Option<Vec<Field>>) -> Result<Answer, Halt> {
    match fields {
        Some(fields) if out.get() != 0 => layout::answer(guest, out, word, &fields),
        _ => Ok(Answer::new(E_FAIL)),
    }
}

/// ID3D11ShaderReflectionConstantBuffer::GetDesc。
///
/// # 契約
/// - 後: D3D11_SHADER_BUFFER_DESC と S_OK。無い定数バッファと NULL の出力先は E_FAIL @test(sake::guests d3dreflect::the_default_host_matches_windows) @test(sake::guests d3dreflectkin::the_default_host_matches_windows)
///
/// # Errors
/// 定数バッファのオブジェクトでないポインタ。出力先に書けない。
pub fn get_desc(mut state: State<'_>, (this, out): (ComObject, Va)) -> Result<Answer, Halt> {
    let fields = state.reflections.buffer(this.0)?.map(|(held, _, found)| {
        let mut fields = vec![Field::Address(address(held.block, Some(found.name.place)))];
        fields.extend([found.kind, found.count, found.size, found.flags].map(Field::Value));
        fields
    });
    describe_piece(&mut state.guest, out, state.word, fields)
}

/// ID3D11ShaderReflectionConstantBuffer::GetVariableByIndex の引き方: 番号の変数。
pub struct VariableByIndex;

impl Lookup for VariableByIndex {
    type Args = (ComObject, Index);
    const MISSING: Missing = Missing::Variable;

    fn find(state: &mut State<'_>, (this, index): Self::Args) -> Result<Option<u32>, Halt> {
        Ok(state.reflections.buffer(this.0)?.and_then(|(held, _, found)| held.owned.variables.get(found.variables.clone().nth(host_len(index.0))?).copied()))
    }
}

/// ID3D11ShaderReflectionConstantBuffer::GetVariableByName の引き方: 名前の変数。
pub struct VariableByName;

impl Lookup for VariableByName {
    type Args = (ComObject, Va);
    const MISSING: Missing = Missing::Variable;

    fn find(state: &mut State<'_>, (this, text): Self::Args) -> Result<Option<u32>, Halt> {
        let label = read_label(&mut state.guest, text)?;
        Ok(state.reflections.buffer(this.0)?.and_then(|(held, resources, found)| {
            let variables = resources.variables.get(found.variables.clone())?;
            let index = named(variables.iter().map(|variable| &variable.name), label.as_ref())?;
            held.owned.variables.get(found.variables.clone().nth(index)?).copied()
        }))
    }
}

/// ID3D11ShaderReflectionVariable::GetDesc。
///
/// # 契約
/// - 後: D3D11_SHADER_VARIABLE_DESC と S_OK。無い変数と NULL の出力先は E_FAIL @test(sake::guests d3dreflect::the_default_host_matches_windows) @test(sake::guests d3dreflectkin::the_default_host_matches_windows)
///
/// # Errors
/// 変数のオブジェクトでないポインタ。出力先に書けない。
pub fn variable_get_desc(mut state: State<'_>, (this, out): (ComObject, Va)) -> Result<Answer, Halt> {
    let fields = state.reflections.variable(this.0)?.map(|(held, _, found)| {
        let mut fields = vec![Field::Address(address(held.block, Some(found.name.place)))];
        fields.extend([found.start, found.size, found.flags].map(Field::Value));
        fields.push(Field::Address(address(held.block, found.initial)));
        fields.extend(found.uses.map(Field::Value));
        fields
    });
    describe_piece(&mut state.guest, out, state.word, fields)
}

/// ID3D11ShaderReflectionVariable::GetType の引き方: 変数の型。
pub struct VariableType;

impl Lookup for VariableType {
    type Args = (ComObject,);
    const MISSING: Missing = Missing::Kind;

    fn find(state: &mut State<'_>, (this,): Self::Args) -> Result<Option<u32>, Halt> {
        Ok(state.reflections.variable(this.0)?.and_then(|(held, _, found)| held.owned.types.get(found.kind).copied()))
    }
}

/// ID3D11ShaderReflectionVariable::GetBuffer の引き方: 変数の入る定数バッファ。
pub struct VariableBuffer;

impl Lookup for VariableBuffer {
    type Args = (ComObject,);
    const MISSING: Missing = Missing::Buffer;

    fn find(state: &mut State<'_>, (this,): Self::Args) -> Result<Option<u32>, Halt> {
        Ok(state.reflections.variable(this.0)?.and_then(|(held, _, found)| held.owned.buffers.get(found.buffer).copied()))
    }
}

/// ID3D11ShaderReflectionVariable::GetInterfaceSlot。
///
/// # 契約
/// - 後: 配列の番号のインターフェイスの番号。インターフェイスの変数でないか、配列の外なら -1 @test(sake::guests d3dreflectkin::the_default_host_matches_windows)
///
/// # Errors
/// 変数のオブジェクトでないポインタ。
pub fn variable_get_interface_slot(reflections: &mut Reflections, (this, index): (ComObject, Index)) -> Result<Answer, Halt> {
    let found = reflections.variable(this.0)?;
    Ok(Answer::new(found.map(|(_, _, found)| interface_slot(Slots { first: found.slot, size: found.size }, index.0)).absent(Absent::Omitted, u32::MAX)))
}
