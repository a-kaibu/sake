//! 定数バッファと変数を尋ねる方法。
use super::*;

/// ID3D11ShaderReflectionConstantBuffer::GetDesc。
///
/// # 契約
/// - 拒む: 定数バッファのオブジェクトでないポインタなら `End`
/// - 後: D3D11_SHADER_BUFFER_DESC と S_OK。無い定数バッファと NULL の出力先は E_FAIL @test(sake::guests d3dreflect::the_default_host_matches_windows) @test(sake::guests d3dreflectkin::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<D3dcompiler>, (ComObject, Va)) -> Result<Reply, End>)]
pub(in crate::d3dcompiler) fn buffer_get_desc(ctx: &mut Ctx<'_, '_, D3dcompiler>, (this, out): (ComObject, Va)) -> Result<Reply, End> {
    let found = buffer(ctx, "ID3D11ShaderReflectionConstantBuffer::GetDesc", this.0)?;
    let words = found.map(|(held, _, found)| vec![address(held.block, Some(found.name.place)), found.kind, found.count, found.size, found.flags]);
    describe_piece(ctx, out, words)
}

/// ID3D11ShaderReflectionConstantBuffer::GetVariableByIndex。
///
/// # 契約
/// - 拒む: 定数バッファのオブジェクトでないポインタなら `End`
/// - 後: 番号の変数。無ければ、無い変数のオブジェクト @test(sake::guests d3dreflect::the_default_host_matches_windows) @test(sake::guests d3dreflectkin::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<D3dcompiler>, (ComObject, Index)) -> Result<Reply, End>)]
pub(in crate::d3dcompiler) fn buffer_get_variable_by_index(ctx: &mut Ctx<'_, '_, D3dcompiler>, (this, index): (ComObject, Index)) -> Result<Reply, End> {
    let found = buffer(ctx, "ID3D11ShaderReflectionConstantBuffer::GetVariableByIndex", this.0)?.and_then(|(held, _, found)| held.owned.variable(found.variables.clone().nth(host_len(index.0))?));
    Nothing::or(ctx, found, |nothing| nothing.variable)
}

/// ID3D11ShaderReflectionConstantBuffer::GetVariableByName。
///
/// # 契約
/// - 拒む: 定数バッファのオブジェクトでないポインタなら `End`。名前を読めなければ access violation
/// - 後: 名前の変数。NULL か無い名前なら、無い変数のオブジェクト @test(sake::guests d3dreflectkin::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<D3dcompiler>, (ComObject, Va)) -> Result<Reply, End>)]
pub(in crate::d3dcompiler) fn buffer_get_variable_by_name(ctx: &mut Ctx<'_, '_, D3dcompiler>, (this, text): (ComObject, Va)) -> Result<Reply, End> {
    let label = match read_label(ctx, text)? {
        Ok(label) => label,
        Err(reply) => return Ok(reply),
    };
    let found = buffer(ctx, "ID3D11ShaderReflectionConstantBuffer::GetVariableByName", this.0)?.and_then(|(held, resources, found)| {
        let variables = resources.variables.get(found.variables.clone())?;
        let index = named(variables.iter().map(|variable| &variable.name), label.as_ref())?;
        held.owned.variable(found.variables.clone().nth(index)?)
    });
    Nothing::or(ctx, found, |nothing| nothing.variable)
}

/// ID3D11ShaderReflectionVariable::GetDesc。
///
/// # 契約
/// - 拒む: 変数のオブジェクトでないポインタなら `End`
/// - 後: D3D11_SHADER_VARIABLE_DESC と S_OK。無い変数と NULL の出力先は E_FAIL @test(sake::guests d3dreflect::the_default_host_matches_windows) @test(sake::guests d3dreflectkin::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<D3dcompiler>, (ComObject, Va)) -> Result<Reply, End>)]
pub(in crate::d3dcompiler) fn variable_get_desc(ctx: &mut Ctx<'_, '_, D3dcompiler>, (this, out): (ComObject, Va)) -> Result<Reply, End> {
    let words = variable(ctx, "ID3D11ShaderReflectionVariable::GetDesc", this.0)?.map(|(held, _, found)| {
        let mut words = vec![address(held.block, Some(found.name.place)), found.start, found.size, found.flags, address(held.block, found.initial)];
        words.extend(found.uses);
        words
    });
    describe_piece(ctx, out, words)
}

/// ID3D11ShaderReflectionVariable::GetType。
///
/// # 契約
/// - 拒む: 変数のオブジェクトでないポインタなら `End`
/// - 後: 変数の型。無い変数なら、無い型のオブジェクト @test(sake::guests d3dreflect::the_default_host_matches_windows) @test(sake::guests d3dreflectkin::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<D3dcompiler>, (ComObject,)) -> Result<Reply, End>)]
pub(in crate::d3dcompiler) fn variable_get_type(ctx: &mut Ctx<'_, '_, D3dcompiler>, (this,): (ComObject,)) -> Result<Reply, End> {
    let found = variable(ctx, "ID3D11ShaderReflectionVariable::GetType", this.0)?.and_then(|(held, _, found)| held.owned.types.get(found.kind).copied());
    Nothing::or(ctx, found, |nothing| nothing.kind)
}

/// ID3D11ShaderReflectionVariable::GetBuffer。
///
/// # 契約
/// - 拒む: 変数のオブジェクトでないポインタなら `End`
/// - 後: 変数の入る定数バッファ。無い変数なら、無い定数バッファのオブジェクト @test(sake::guests d3dreflect::the_default_host_matches_windows) @test(sake::guests d3dreflectkin::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<D3dcompiler>, (ComObject,)) -> Result<Reply, End>)]
pub(in crate::d3dcompiler) fn variable_get_buffer(ctx: &mut Ctx<'_, '_, D3dcompiler>, (this,): (ComObject,)) -> Result<Reply, End> {
    let found = variable(ctx, "ID3D11ShaderReflectionVariable::GetBuffer", this.0)?.and_then(|(held, _, found)| held.owned.buffer(found.buffer));
    Nothing::or(ctx, found, |nothing| nothing.buffer)
}

/// ID3D11ShaderReflectionVariable::GetInterfaceSlot。
///
/// # 契約
/// - 拒む: 変数のオブジェクトでないポインタなら `End`
/// - 後: 配列の番号のインターフェイスの番号。インターフェイスの変数でないか、配列の外なら -1 @test(sake::guests d3dreflectkin::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<D3dcompiler>, (ComObject, Index)) -> Result<Reply, End>)]
pub(in crate::d3dcompiler) fn variable_get_interface_slot(ctx: &mut Ctx<'_, '_, D3dcompiler>, (this, index): (ComObject, Index)) -> Result<Reply, End> {
    let found = variable(ctx, "ID3D11ShaderReflectionVariable::GetInterfaceSlot", this.0)?;
    Ok(Reply::Return(found.map(|(_, _, found)| interface_slot(sake_shader::resources::Slots { first: found.slot, size: found.size }, index.0)).absent(Absent::Omitted, u32::MAX)))
}
