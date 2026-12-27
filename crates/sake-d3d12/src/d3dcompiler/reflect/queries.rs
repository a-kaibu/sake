//! 反射の結果を尋ねる方法。
use super::*;

/// ID3D11ShaderReflection::GetDesc。
///
/// # 契約
/// - 拒む: 反映でないポインタなら `End`
/// - 後: NULL の出力先は E_FAIL、他は D3D11_SHADER_DESC と S_OK @test(sake::guests d3dreflect::the_default_host_matches_windows) @test(sake::guests d3dreflectkin::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<D3dcompiler>, (ComObject, Va)) -> Result<Reply, End>)]
pub(in crate::d3dcompiler) fn get_desc(ctx: &mut Ctx<'_, '_, D3dcompiler>, (this, out): (ComObject, Va)) -> Result<Reply, End> {
    let held = held(ctx, "ID3D11ShaderReflection::GetDesc", this.0)?;
    let words = held.read.described(held.block);
    if out.get() == 0 { Ok(Reply::Return(E_FAIL)) } else { describe(ctx, out, &words) }
}

/// 名前の引数 `text` を読む。
///
/// # 契約
/// - 拒む: 止める失敗なら `End`
/// - 後: `block` の写しより短い文字列。NULL か、それより長ければ (どの名前とも違うので) `None`、読めなければ access violation の答え @test(sake::guests d3dreflectkin::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 読むために借りる。ゲストの状態は変えない
#[flux_rs::spec(fn(&mut Ctx<D3dcompiler>, Va) -> Result<Result<Option<Vec<u8>>, Reply>, End>)]
pub(in crate::d3dcompiler) fn read_label(ctx: &mut Ctx<'_, '_, D3dcompiler>, text: Va) -> Result<Result<Option<Vec<u8>>, Reply>, End> {
    /// 入れ物の中の名前の長さの上限。
    const LONGEST: usize = 1 << 20;
    if text.get() == 0 {
        return Ok(Ok(None));
    }
    abi::read_c_string(ctx.process(), ctx.env(), text, LONGEST).or_raise(ctx.at())
}

/// 並び `names` の中で名前が `label` のものの番号。
///
/// # 契約
/// - 拒む: 名前が無いか、どれとも違えば `None`
/// - 後: 大文字と小文字も同じ、最初のものの番号 @kani(d3dcompiler_reflection_names) @test(sake::guests d3dreflectkin::the_default_host_matches_windows)
pub(in crate::d3dcompiler) fn named<'n>(mut names: impl Iterator<Item = &'n Name>, label: Option<&Vec<u8>>) -> Option<usize> {
    let label = label?;
    names.position(|name| name.text == *label)
}

/// `this` の反映と、その中で `pick` が選ぶ、名前が `text` のものの番号。
///
/// # 契約
/// - 拒む: 反映でないポインタなら `End`
/// - 後: 反映の情報が無いか、NULL か無い名前なら `None`。名前を読めなければ access violation の答え @test(sake::guests d3dreflectkin::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 名前を読むために借りる。ゲストの状態は変えない
#[flux_rs::spec(fn(&mut Ctx<D3dcompiler>, &str, (u32, Va), _) -> Result<Result<Option<(&Held, usize)>, Reply>, End>)]
pub(super) fn find_named<'c>(
    ctx: &'c mut Ctx<'_, '_, D3dcompiler>,
    api: &'static str,
    (this, text): (u32, Va),
    pick: impl Fn(&Resources, Option<&Vec<u8>>) -> Option<usize>,
) -> Result<Result<Option<(&'c Held, usize)>, Reply>, End> {
    let label = match read_label(ctx, text)? {
        Ok(label) => label,
        Err(reply) => return Ok(Err(reply)),
    };
    let held = held(ctx, api, this)?;
    Ok(Ok(held.read.resources.as_ref().and_then(|found| pick(found, label.as_ref())).map(|index| (held, index))))
}

/// ID3D11ShaderReflection::GetConstantBufferByIndex。
///
/// # 契約
/// - 拒む: 反映でないポインタなら `End`
/// - 後: 番号の定数バッファ。無ければ、無い定数バッファのオブジェクト @test(sake::guests d3dreflect::the_default_host_matches_windows) @test(sake::guests d3dreflectkin::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<D3dcompiler>, (ComObject, Index)) -> Result<Reply, End>)]
pub(in crate::d3dcompiler) fn get_constant_buffer_by_index(ctx: &mut Ctx<'_, '_, D3dcompiler>, (this, index): (ComObject, Index)) -> Result<Reply, End> {
    let found = held(ctx, "ID3D11ShaderReflection::GetConstantBufferByIndex", this.0)?.owned.buffer(sake::guest::host_len(index.0));
    Nothing::or(ctx, found, |nothing| nothing.buffer)
}

/// ID3D11ShaderReflection::GetConstantBufferByName。
///
/// # 契約
/// - 拒む: 反映でないポインタなら `End`。名前を読めなければ access violation
/// - 後: 名前の定数バッファ。NULL か無い名前なら、無い定数バッファのオブジェクト @test(sake::guests d3dreflect::the_default_host_matches_windows) @test(sake::guests d3dreflectkin::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<D3dcompiler>, (ComObject, Va)) -> Result<Reply, End>)]
pub(in crate::d3dcompiler) fn get_constant_buffer_by_name(ctx: &mut Ctx<'_, '_, D3dcompiler>, (this, text): (ComObject, Va)) -> Result<Reply, End> {
    let found = match find_named(ctx, "ID3D11ShaderReflection::GetConstantBufferByName", (this.0, text), |found, label| named(found.buffers.iter().map(|buffer| &buffer.name), label))? {
        Ok(found) => found.and_then(|(held, index)| held.owned.buffer(index)),
        Err(reply) => return Ok(reply),
    };
    Nothing::or(ctx, found, |nothing| nothing.buffer)
}

/// 割り当て `wanted` の D3D11_SHADER_INPUT_BIND_DESC (Direct3D 12 の IID で作った反映では、空間と番号の付いた D3D12_SHADER_INPUT_BIND_DESC) を書く。
///
/// # 契約
/// - 拒む: 反映でないポインタなら `End`
/// - 後: 無い割り当てと NULL の出力先は E_INVALIDARG で何も書かず、他は S_OK @test(sake::guests d3dreflect::the_default_host_matches_windows) @test(sake::guests d3dreflectkin::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<D3dcompiler>, &str, u32, _, Va) -> Result<Reply, End>)]
pub(super) fn describe_binding(ctx: &mut Ctx<'_, '_, D3dcompiler>, api: &'static str, this: u32, wanted: impl Fn(&[Binding]) -> Option<usize>, out: Va) -> Result<Reply, End> {
    let held = held(ctx, api, this)?;
    let bindings = held.read.resources.as_ref().map(|found| found.bindings.as_slice()).absent(Absent::Omitted, &[]);
    let (Some(binding), true) = (wanted(bindings).and_then(|index| bindings.get(index)), out.get() != 0) else { return Ok(Reply::Return(E_INVALIDARG)) };
    let mut words = vec![address(held.block, Some(binding.name.place))];
    words.extend(binding.shape);
    if held.twelve {
        words.extend(binding.space);
    }
    describe(ctx, out, &words)
}

/// ID3D11ShaderReflection::GetResourceBindingDesc。
///
/// # 契約
/// - 拒む: 反映でないポインタなら `End`
/// - 後: 番号の割り当ての [`describe_binding`] の答え @test(sake::guests d3dreflect::the_default_host_matches_windows) @test(sake::guests d3dreflectkin::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<D3dcompiler>, (ComObject, Index, Va)) -> Result<Reply, End>)]
pub(in crate::d3dcompiler) fn get_resource_binding_desc(ctx: &mut Ctx<'_, '_, D3dcompiler>, (this, index, out): (ComObject, Index, Va)) -> Result<Reply, End> {
    describe_binding(ctx, "ID3D11ShaderReflection::GetResourceBindingDesc", this.0, |_| Some(sake::guest::host_len(index.0)), out)
}

/// ID3D11ShaderReflection::GetResourceBindingDescByName。
///
/// # 契約
/// - 拒む: 反映でないポインタなら `End`。名前を読めなければ access violation
/// - 後: 名前の割り当ての [`describe_binding`] の答え。NULL か無い名前なら E_INVALIDARG @test(sake::guests d3dreflect::the_default_host_matches_windows) @test(sake::guests d3dreflectkin::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<D3dcompiler>, (ComObject, Va, Va)) -> Result<Reply, End>)]
pub(in crate::d3dcompiler) fn get_resource_binding_desc_by_name(ctx: &mut Ctx<'_, '_, D3dcompiler>, (this, text, out): (ComObject, Va, Va)) -> Result<Reply, End> {
    let label = match read_label(ctx, text)? {
        Ok(label) => label,
        Err(reply) => return Ok(reply),
    };
    describe_binding(ctx, "ID3D11ShaderReflection::GetResourceBindingDescByName", this.0, |bindings| named(bindings.iter().map(|binding| &binding.name), label.as_ref()), out)
}

/// 署名の要素 `parameter` の D3D11_SIGNATURE_PARAMETER_DESC。名前は入れ物の写しの先頭 `block` からの番地。
///
/// # 契約
/// - 後: 名前・意味の番号・レジスタ・決まった意味・要素の型・二つの要素の組・流れ・精度の順の語 @test(sake::guests d3dreflect::the_default_host_matches_windows)
pub(super) fn parameter_words(block: u32, parameter: &Parameter) -> [u32; 8] {
    [
        address(block, Some(parameter.name.place)),
        parameter.index,
        parameter.register,
        parameter.system,
        parameter.component,
        u32::from(parameter.masks),
        parameter.stream,
        parameter.precision,
    ]
}

/// 署名 `which` (入力 0・出力 1・パッチの定数 2) の `index` 番目の要素を書く。
///
/// # 契約
/// - 拒む: 反映でないポインタなら `End`
/// - 後: 無い要素と NULL の出力先は E_INVALIDARG で何も書かず、他は D3D11_SIGNATURE_PARAMETER_DESC と S_OK @test(sake::guests d3dreflect::the_default_host_matches_windows) @test(sake::guests d3dreflectkin::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<D3dcompiler>, &str, usize, (ComObject, Index, Va)) -> Result<Reply, End>)]
pub(super) fn describe_parameter(ctx: &mut Ctx<'_, '_, D3dcompiler>, api: &'static str, which: usize, (this, index, out): (ComObject, Index, Va)) -> Result<Reply, End> {
    let held = held(ctx, api, this.0)?;
    let found = held.read.signatures.get(which).and_then(|one| one.get(sake::guest::host_len(index.0)));
    let (Some(parameter), true) = (found, out.get() != 0) else { return Ok(Reply::Return(E_INVALIDARG)) };
    let words = parameter_words(held.block, parameter);
    describe(ctx, out, &words)
}

/// ID3D11ShaderReflection::GetInputParameterDesc。
///
/// # 契約
/// - 拒む: 反映でないポインタなら `End`
/// - 後: 入力の [`describe_parameter`] の答え @test(sake::guests d3dreflect::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<D3dcompiler>, (ComObject, Index, Va)) -> Result<Reply, End>)]
pub(in crate::d3dcompiler) fn get_input_parameter_desc(ctx: &mut Ctx<'_, '_, D3dcompiler>, args: (ComObject, Index, Va)) -> Result<Reply, End> {
    describe_parameter(ctx, "ID3D11ShaderReflection::GetInputParameterDesc", 0, args)
}

/// ID3D11ShaderReflection::GetOutputParameterDesc。
///
/// # 契約
/// - 拒む: 反映でないポインタなら `End`
/// - 後: 出力の [`describe_parameter`] の答え @test(sake::guests d3dreflect::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<D3dcompiler>, (ComObject, Index, Va)) -> Result<Reply, End>)]
pub(in crate::d3dcompiler) fn get_output_parameter_desc(ctx: &mut Ctx<'_, '_, D3dcompiler>, args: (ComObject, Index, Va)) -> Result<Reply, End> {
    describe_parameter(ctx, "ID3D11ShaderReflection::GetOutputParameterDesc", 1, args)
}

/// ID3D11ShaderReflection::GetPatchConstantParameterDesc。
///
/// # 契約
/// - 拒む: 反映でないポインタなら `End`
/// - 後: パッチの定数の [`describe_parameter`] の答え @test(sake::guests d3dreflect::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<D3dcompiler>, (ComObject, Index, Va)) -> Result<Reply, End>)]
pub(in crate::d3dcompiler) fn get_patch_constant_parameter_desc(ctx: &mut Ctx<'_, '_, D3dcompiler>, args: (ComObject, Index, Va)) -> Result<Reply, End> {
    describe_parameter(ctx, "ID3D11ShaderReflection::GetPatchConstantParameterDesc", 2, args)
}

/// ID3D11ShaderReflection::GetVariableByName。
///
/// # 契約
/// - 拒む: 反映でないポインタなら `End`。名前を読めなければ access violation
/// - 後: 全ての定数バッファを順に見た、名前の変数。NULL か無い名前なら、無い変数のオブジェクト @test(sake::guests d3dreflectkin::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<D3dcompiler>, (ComObject, Va)) -> Result<Reply, End>)]
pub(in crate::d3dcompiler) fn get_variable_by_name(ctx: &mut Ctx<'_, '_, D3dcompiler>, (this, text): (ComObject, Va)) -> Result<Reply, End> {
    let found = match find_named(ctx, "ID3D11ShaderReflection::GetVariableByName", (this.0, text), |found, label| named(found.variables.iter().map(|variable| &variable.name), label))? {
        Ok(found) => found.and_then(|(held, index)| held.owned.variable(index)),
        Err(reply) => return Ok(reply),
    };
    Nothing::or(ctx, found, |nothing| nothing.variable)
}

/// ID3D11ShaderReflection::GetNumInterfaceSlots。
///
/// # 契約
/// - 拒む: 反映でないポインタと、反映の情報の無いシェーダー ([`D3dcompilerCase::SlotsWithoutResources`]) なら `End`
/// - 後: インターフェイスの数 (5.0 より前は 0) @test(sake::guests d3dreflect::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<D3dcompiler>, (ComObject,)) -> Result<Reply, End>)]
pub(in crate::d3dcompiler) fn get_num_interface_slots(ctx: &mut Ctx<'_, '_, D3dcompiler>, (this,): (ComObject,)) -> Result<Reply, End> {
    const NAME: &str = "ID3D11ShaderReflection::GetNumInterfaceSlots";
    let found = held(ctx, NAME, this.0)?.read.resources.as_ref().ok_or(unsupported(NAME, D3dcompilerCase::SlotsWithoutResources))?;
    Ok(Reply::Return(found.slots))
}

/// ID3D11ShaderReflection::GetMinFeatureLevel。
///
/// # 契約
/// - 拒む: 反映でないポインタなら `End`
/// - 後: NULL の出力先と、知らない版は E_INVALIDARG で何も書かない。機能レベルのある版はそれと S_OK、無い古い版は -1 と S_FALSE @test(sake::guests d3dreflect::the_default_host_matches_windows) @test(sake::guests d3dreflectedge::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<D3dcompiler>, (ComObject, Va)) -> Result<Reply, End>)]
pub(in crate::d3dcompiler) fn get_min_feature_level(ctx: &mut Ctx<'_, '_, D3dcompiler>, (this, out): (ComObject, Va)) -> Result<Reply, End> {
    let level = held(ctx, "ID3D11ShaderReflection::GetMinFeatureLevel", this.0)?.read.level;
    let (word, answer) = match level {
        _ if out.get() == 0 => return Ok(Reply::Return(E_INVALIDARG)),
        Level::Unknown => return Ok(Reply::Return(E_INVALIDARG)),
        Level::Known(level) => (level, S_OK),
        Level::Ancient => (u32::MAX, S_FALSE),
    };
    Ok(match ctx.write_or_raise(out, &word.to_le_bytes())? {
        Ok(()) => Reply::Return(answer),
        Err(reply) => reply,
    })
}

/// ID3D11ShaderReflection::GetThreadGroupSize。
///
/// # 契約
/// - 拒む: 反映でないポインタなら `End`
/// - 後: 三つの大きさの積。NULL でない出力先には、それぞれの大きさを書く (宣言の無いシェーダーでは全て 0) @test(sake::guests d3dreflect::the_default_host_matches_windows) @test(sake::guests d3dreflectkin::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<D3dcompiler>, (ComObject, Va, Va, Va)) -> Result<Reply, End>)]
pub(in crate::d3dcompiler) fn get_thread_group_size(ctx: &mut Ctx<'_, '_, D3dcompiler>, (this, x, y, z): (ComObject, Va, Va, Va)) -> Result<Reply, End> {
    let group = held(ctx, "ID3D11ShaderReflection::GetThreadGroupSize", this.0)?.read.program.group;
    for (size, out) in group.iter().zip([x, y, z]) {
        if out.get() != 0 && let Err(reply) = ctx.write_or_raise(out, &size.to_le_bytes())? {
            return Ok(reply);
        }
    }
    Ok(Reply::Return(Group { sides: group }.threads()))
}

/// ID3D11ShaderReflection::GetRequiresFlags。
///
/// # 契約
/// - 拒む: 反映でないポインタなら `End`
/// - 後: 要る機能の 64 ビットの旗 @test(sake::guests d3dreflect::the_default_host_matches_windows) @test(sake::guests d3dreflectedge::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<D3dcompiler>, (ComObject,)) -> Result<Reply, End>)]
pub(in crate::d3dcompiler) fn get_requires_flags(ctx: &mut Ctx<'_, '_, D3dcompiler>, (this,): (ComObject,)) -> Result<Reply, End> {
    Ok(Reply::Return64(u64::from(held(ctx, "ID3D11ShaderReflection::GetRequiresFlags", this.0)?.read.needs)))
}
