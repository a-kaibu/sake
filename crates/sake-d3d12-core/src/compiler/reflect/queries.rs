//! 反映そのものの方法。

use sake_num::{Absent, OrAbsent as _, host_len};
use sake_shader::program::Level;
use sake_shader::reflection::address;
use sake_shader::resources::{Binding, Resources};
use sake_shader::signature::Parameter;
use sake_winapi::args::{ComObject, Index};
use sake_winapi::guest::{Guest, Va};
use sake_winapi::step::{Answer, Halt};

use super::super::Group;
use super::super::cases::D3dcompilerCase;
use super::super::container::E_FAIL;
use super::layout::{self, Field};
use super::objects::{Lookup, Missing, named};
use super::{E_INVALIDARG, Held, Reflections, S_FALSE, S_OK, State};

/// 名前の引数の長さの上限 (入れ物の中の名前より長ければ、どの名前とも違う)。
const LONGEST: usize = 1 << 20;

/// 名前の引数 `text` を読む。NULL と、[`LONGEST`] より長い文字列は `None`。
///
/// # Errors
/// 読めない。
pub(crate) fn read_label(guest: &mut Guest<'_>, text: Va) -> Result<Option<Vec<u8>>, Halt> {
    if text.get() == 0 {
        return Ok(None);
    }
    guest.c_string(text, LONGEST)
}

/// `this` の反映と、その中で `pick` が選ぶ、名前が `text` のものの番号。
fn find_named<'s>(state: &'s mut State<'_>, (this, text): (u32, Va), pick: impl Fn(&Resources, Option<&Vec<u8>>) -> Option<usize>) -> Result<Option<(&'s Held, usize)>, Halt> {
    let label = read_label(&mut state.guest, text)?;
    let held = state.reflections.held(this)?;
    Ok(held.read.resources.as_ref().and_then(|found| pick(found, label.as_ref())).map(|index| (held, index)))
}

/// ID3D11ShaderReflection::GetDesc。
///
/// # 契約
/// - 後: NULL の出力先は E_FAIL、他は D3D11_SHADER_DESC と S_OK @test(sake::guests d3dreflect::the_default_host_matches_windows) @test(sake::guests d3dreflectkin::the_default_host_matches_windows)
///
/// # Errors
/// 反映でないポインタ。出力先に書けない。
pub fn get_desc(mut state: State<'_>, (this, out): (ComObject, Va)) -> Result<Answer, Halt> {
    let held = state.reflections.held(this.0)?;
    let words = held.read.described(held.block);
    // 二つ目の欄 Creator だけが番地。
    let fields: Vec<Field> = words.iter().enumerate().map(|(index, &word)| if index == 1 { Field::Address(word) } else { Field::Value(word) }).collect();
    if out.get() == 0 { Ok(Answer::new(E_FAIL)) } else { layout::answer(&mut state.guest, out, state.word, &fields) }
}

/// ID3D11ShaderReflection::GetConstantBufferByIndex の引き方: 番号の定数バッファ。
pub struct ConstantBufferByIndex;

impl Lookup for ConstantBufferByIndex {
    type Args = (ComObject, Index);
    const MISSING: Missing = Missing::Buffer;

    fn find(state: &mut State<'_>, (this, index): Self::Args) -> Result<Option<u32>, Halt> {
        Ok(state.reflections.held(this.0)?.owned.buffers.get(host_len(index.0)).copied())
    }
}

/// ID3D11ShaderReflection::GetConstantBufferByName の引き方: 名前の定数バッファ。
pub struct ConstantBufferByName;

impl Lookup for ConstantBufferByName {
    type Args = (ComObject, Va);
    const MISSING: Missing = Missing::Buffer;

    fn find(state: &mut State<'_>, (this, text): Self::Args) -> Result<Option<u32>, Halt> {
        let found = find_named(state, (this.0, text), |found, label| named(found.buffers.iter().map(|buffer| &buffer.name), label))?;
        Ok(found.and_then(|(held, index)| held.owned.buffers.get(index).copied()))
    }
}

/// ID3D11ShaderReflection::GetVariableByName の引き方: 全ての定数バッファを順に見た、名前の変数。
pub struct VariableByName;

impl Lookup for VariableByName {
    type Args = (ComObject, Va);
    const MISSING: Missing = Missing::Variable;

    fn find(state: &mut State<'_>, (this, text): Self::Args) -> Result<Option<u32>, Halt> {
        let found = find_named(state, (this.0, text), |found, label| named(found.variables.iter().map(|variable| &variable.name), label))?;
        Ok(found.and_then(|(held, index)| held.owned.variables.get(index).copied()))
    }
}

/// 割り当て `wanted` の D3D11_SHADER_INPUT_BIND_DESC (Direct3D 12 の IID で作った反映では、空間と番号の付いた D3D12_SHADER_INPUT_BIND_DESC) を書く。
/// 無い割り当てと NULL の出力先は E_INVALIDARG で何も書かない。
fn describe_binding(state: &mut State<'_>, this: u32, wanted: impl Fn(&[Binding]) -> Option<usize>, out: Va) -> Result<Answer, Halt> {
    let held = state.reflections.held(this)?;
    let bindings = held.read.resources.as_ref().map(|found| found.bindings.as_slice()).absent(Absent::Omitted, &[]);
    let (Some(binding), true) = (wanted(bindings).and_then(|index| bindings.get(index)), out.get() != 0) else { return Ok(Answer::new(E_INVALIDARG)) };
    let mut fields = vec![Field::Address(address(held.block, Some(binding.name.place)))];
    fields.extend(binding.shape.map(Field::Value));
    if held.twelve {
        fields.extend(binding.space.map(Field::Value));
    }
    layout::answer(&mut state.guest, out, state.word, &fields)
}

/// ID3D11ShaderReflection::GetResourceBindingDesc。
///
/// # 契約
/// - 後: 番号の割り当ての答え @test(sake::guests d3dreflect::the_default_host_matches_windows) @test(sake::guests d3dreflectkin::the_default_host_matches_windows)
///
/// # Errors
/// 反映でないポインタ。出力先に書けない。
pub fn get_resource_binding_desc(mut state: State<'_>, (this, index, out): (ComObject, Index, Va)) -> Result<Answer, Halt> {
    describe_binding(&mut state, this.0, |_| Some(host_len(index.0)), out)
}

/// ID3D11ShaderReflection::GetResourceBindingDescByName。
///
/// # 契約
/// - 後: 名前の割り当ての答え。NULL か無い名前なら E_INVALIDARG @test(sake::guests d3dreflect::the_default_host_matches_windows) @test(sake::guests d3dreflectkin::the_default_host_matches_windows)
///
/// # Errors
/// 反映でないポインタ。名前を読めないか、出力先に書けない。
pub fn get_resource_binding_desc_by_name(mut state: State<'_>, (this, text, out): (ComObject, Va, Va)) -> Result<Answer, Halt> {
    let label = read_label(&mut state.guest, text)?;
    describe_binding(&mut state, this.0, |bindings| named(bindings.iter().map(|binding| &binding.name), label.as_ref()), out)
}

/// 署名の要素 `parameter` の D3D11_SIGNATURE_PARAMETER_DESC。名前は入れ物の写しの先頭 `block` からの番地。
fn parameter_fields(block: u32, parameter: &Parameter) -> [Field; 8] {
    [
        Field::Address(address(block, Some(parameter.name.place))),
        Field::Value(parameter.index),
        Field::Value(parameter.register),
        Field::Value(parameter.system),
        Field::Value(parameter.component),
        Field::Value(u32::from(parameter.masks)),
        Field::Value(parameter.stream),
        Field::Value(parameter.precision),
    ]
}

/// 署名 `which` (入力 0・出力 1・パッチの定数 2) の `index` 番目の要素を書く。無い要素と NULL の出力先は E_INVALIDARG で何も書かない。
fn describe_parameter(mut state: State<'_>, which: usize, (this, index, out): (ComObject, Index, Va)) -> Result<Answer, Halt> {
    let held = state.reflections.held(this.0)?;
    let found = held.read.signatures.get(which).and_then(|one| one.get(host_len(index.0)));
    let (Some(parameter), true) = (found, out.get() != 0) else { return Ok(Answer::new(E_INVALIDARG)) };
    let fields = parameter_fields(held.block, parameter);
    layout::answer(&mut state.guest, out, state.word, &fields)
}

/// ID3D11ShaderReflection::GetInputParameterDesc。
///
/// # 契約
/// - 後: 入力の要素の答え @test(sake::guests d3dreflect::the_default_host_matches_windows)
///
/// # Errors
/// 反映でないポインタ。出力先に書けない。
pub fn get_input_parameter_desc(state: State<'_>, args: (ComObject, Index, Va)) -> Result<Answer, Halt> {
    describe_parameter(state, 0, args)
}

/// ID3D11ShaderReflection::GetOutputParameterDesc。
///
/// # 契約
/// - 後: 出力の要素の答え @test(sake::guests d3dreflect::the_default_host_matches_windows)
///
/// # Errors
/// 反映でないポインタ。出力先に書けない。
pub fn get_output_parameter_desc(state: State<'_>, args: (ComObject, Index, Va)) -> Result<Answer, Halt> {
    describe_parameter(state, 1, args)
}

/// ID3D11ShaderReflection::GetPatchConstantParameterDesc。
///
/// # 契約
/// - 後: パッチの定数の要素の答え @test(sake::guests d3dreflect::the_default_host_matches_windows)
///
/// # Errors
/// 反映でないポインタ。出力先に書けない。
pub fn get_patch_constant_parameter_desc(state: State<'_>, args: (ComObject, Index, Va)) -> Result<Answer, Halt> {
    describe_parameter(state, 2, args)
}

/// ID3D11ShaderReflection::GetNumInterfaceSlots。
///
/// # 契約
/// - 後: インターフェイスの数 (5.0 より前は 0) @test(sake::guests d3dreflect::the_default_host_matches_windows)
///
/// # Errors
/// 反映でないポインタと、反映の情報の無いシェーダー ([`D3dcompilerCase::SlotsWithoutResources`])。
pub fn get_num_interface_slots(reflections: &mut Reflections, (this,): (ComObject,)) -> Result<Answer, Halt> {
    let found = reflections.held(this.0)?.read.resources.as_ref().ok_or(Halt::Refused(D3dcompilerCase::SlotsWithoutResources.into()))?;
    Ok(Answer::new(found.slots))
}

/// ID3D11ShaderReflection::GetMinFeatureLevel。
///
/// # 契約
/// - 後: NULL の出力先と、知らない版は E_INVALIDARG で何も書かない。機能レベルのある版はそれと S_OK、無い古い版は -1 と S_FALSE @test(sake::guests d3dreflect::the_default_host_matches_windows) @test(sake::guests d3dreflectedge::the_default_host_matches_windows)
///
/// # Errors
/// 反映でないポインタ。出力先に書けない。
pub fn get_min_feature_level(mut state: State<'_>, (this, out): (ComObject, Va)) -> Result<Answer, Halt> {
    let level = state.reflections.held(this.0)?.read.level;
    let (word, answer) = match level {
        _ if out.get() == 0 => return Ok(Answer::new(E_INVALIDARG)),
        Level::Unknown => return Ok(Answer::new(E_INVALIDARG)),
        Level::Known(level) => (level, S_OK),
        Level::Ancient => (u32::MAX, S_FALSE),
    };
    state.guest.write(out, &word.to_le_bytes())?;
    Ok(Answer::new(answer))
}

/// ID3D11ShaderReflection::GetThreadGroupSize。
///
/// # 契約
/// - 後: 三つの大きさの積。NULL でない出力先には、それぞれの大きさを書く (宣言の無いシェーダーでは全て 0) @test(sake::guests d3dreflect::the_default_host_matches_windows) @test(sake::guests d3dreflectkin::the_default_host_matches_windows)
///
/// # Errors
/// 反映でないポインタ。出力先に書けない。
pub fn get_thread_group_size(mut state: State<'_>, (this, x, y, z): (ComObject, Va, Va, Va)) -> Result<Answer, Halt> {
    let group = state.reflections.held(this.0)?.read.program.group;
    for (size, out) in group.iter().zip([x, y, z]) {
        if out.get() != 0 {
            state.guest.write(out, &size.to_le_bytes())?;
        }
    }
    Ok(Answer::new(Group { sides: group }.threads()))
}

/// ID3D11ShaderReflection::GetRequiresFlags。
///
/// # 契約
/// - 後: 要る機能の 64 ビットの旗 @test(sake::guests d3dreflect::the_default_host_matches_windows) @test(sake::guests d3dreflectedge::the_default_host_matches_windows)
///
/// # Errors
/// 反映でないポインタ。
pub fn get_requires_flags(reflections: &mut Reflections, (this,): (ComObject,)) -> Result<Answer, Halt> {
    Ok(Answer::wide(None, u64::from(reflections.held(this.0)?.read.needs)))
}

/// 統計の数を答える方法を作る。
macro_rules! count {
    ($name:ident, $method:literal, $at:literal, $what:literal) => {
        #[doc = concat!("ID3D11ShaderReflection::", $method, " — ", $what, "。")]
        /// # 契約
        /// - 後: 統計の区画の数 (区画が無ければ 0) @test(sake::guests d3dreflect::the_default_host_matches_windows) @test(sake::guests d3dreflectedge::the_default_host_matches_windows)
        ///
        /// # Errors
        /// 反映でないポインタ。
        pub fn $name(reflections: &mut Reflections, (this,): (ComObject,)) -> Result<Answer, Halt> {
            let counts = reflections.held(this.0)?.read.statistics.counts();
            Ok(Answer::new(counts[$at]))
        }
    };
}

count!(get_mov_instruction_count, "GetMovInstructionCount", 0, "値を移す命令の数");
count!(get_movc_instruction_count, "GetMovcInstructionCount", 1, "選んで移す命令の数");
count!(get_conversion_instruction_count, "GetConversionInstructionCount", 2, "型を変える命令の数");
count!(get_bitwise_instruction_count, "GetBitwiseInstructionCount", 3, "ビットの命令の数");
count!(get_gs_input_primitive, "GetGSInputPrimitive", 4, "ジオメトリシェーダーの入力の形");
count!(is_sample_frequency_shader, "IsSampleFrequencyShader", 5, "標本ごとに走るか");
