//! 型を尋ねる方法。
use super::*;

/// ID3D11ShaderReflectionType::GetDesc。
///
/// # 契約
/// - 拒む: 型のオブジェクトでないポインタなら `End`
/// - 後: D3D11_SHADER_TYPE_DESC (5.0 より前は名前が NULL) と S_OK。無い型と NULL の出力先は E_FAIL @test(sake::guests d3dreflect::the_default_host_matches_windows) @test(sake::guests d3dreflectkin::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<D3dcompiler>, (ComObject, Va)) -> Result<Reply, End>)]
pub(in crate::d3dcompiler) fn type_get_desc(ctx: &mut Ctx<'_, '_, D3dcompiler>, (this, out): (ComObject, Va)) -> Result<Reply, End> {
    let words = kind(ctx, "ID3D11ShaderReflectionType::GetDesc", this.0)?.map(|(held, _, found)| {
        let mut words = found.shape.to_vec();
        words.extend([found.offset, address(held.block, found.name.as_ref().map(|name| name.place))]);
        words
    });
    describe_piece(ctx, out, words)
}

/// ID3D11ShaderReflectionType::GetMemberTypeByIndex。
///
/// # 契約
/// - 拒む: 型のオブジェクトでないポインタなら `End`
/// - 後: 番号の持つ変数の型。無ければ、無い型のオブジェクト @test(sake::guests d3dreflect::the_default_host_matches_windows) @test(sake::guests d3dreflectkin::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<D3dcompiler>, (ComObject, Index)) -> Result<Reply, End>)]
pub(in crate::d3dcompiler) fn type_get_member_type_by_index(ctx: &mut Ctx<'_, '_, D3dcompiler>, (this, index): (ComObject, Index)) -> Result<Reply, End> {
    let found = kind(ctx, "ID3D11ShaderReflectionType::GetMemberTypeByIndex", this.0)?.and_then(|(held, _, found)| held.owned.types.get(found.members.get(host_len(index.0))?.1).copied());
    Nothing::or(ctx, found, |nothing| nothing.kind)
}

/// ID3D11ShaderReflectionType::GetMemberTypeByName。
///
/// # 契約
/// - 拒む: 型のオブジェクトでないポインタなら `End`。名前を読めなければ access violation
/// - 後: 名前の持つ変数の型。NULL か無い名前なら、無い型のオブジェクト @test(sake::guests d3dreflect::the_default_host_matches_windows) @test(sake::guests d3dreflectkin::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<D3dcompiler>, (ComObject, Va)) -> Result<Reply, End>)]
pub(in crate::d3dcompiler) fn type_get_member_type_by_name(ctx: &mut Ctx<'_, '_, D3dcompiler>, (this, text): (ComObject, Va)) -> Result<Reply, End> {
    let label = match read_label(ctx, text)? {
        Ok(label) => label,
        Err(reply) => return Ok(reply),
    };
    let found = kind(ctx, "ID3D11ShaderReflectionType::GetMemberTypeByName", this.0)?.and_then(|(held, _, found)| {
        let index = named(found.members.iter().map(|(name, _)| name), label.as_ref())?;
        held.owned.types.get(found.members.get(index)?.1).copied()
    });
    Nothing::or(ctx, found, |nothing| nothing.kind)
}

/// ID3D11ShaderReflectionType::GetMemberTypeName。
///
/// # 契約
/// - 拒む: 型のオブジェクトでないポインタなら `End`
/// - 後: 番号の持つ変数の名前の番地。無い番号なら NULL、無い型なら `$Invalid` の番地 @test(sake::guests d3dreflect::the_default_host_matches_windows) @test(sake::guests d3dreflectkin::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<D3dcompiler>, (ComObject, Index)) -> Result<Reply, End>)]
pub(in crate::d3dcompiler) fn type_get_member_type_name(ctx: &mut Ctx<'_, '_, D3dcompiler>, (this, index): (ComObject, Index)) -> Result<Reply, End> {
    let found = kind(ctx, "ID3D11ShaderReflectionType::GetMemberTypeName", this.0)?.map(|(held, _, found)| address(held.block, found.members.get(host_len(index.0)).map(|(name, _)| name.place)));
    Nothing::or(ctx, found, |nothing| nothing.label)
}

/// 型 `this` と `other` の比べ方 `same` の答え。
///
/// # 契約
/// - 拒む: 型のオブジェクトでないポインタなら `End`
/// - 後: `this` が無い型なら E_FAIL、`other` が無い型か `same` が偽なら S_FALSE、真なら S_OK。`other` の先頭を読めなければ access violation の答え @test(sake::guests d3dreflectkin::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 読むために借りる。ゲストの状態は変えない
#[flux_rs::spec(fn(&mut Ctx<D3dcompiler>, &str, (ComObject, Va), _) -> Result<Reply, End>)]
pub(super) fn compare(ctx: &mut Ctx<'_, '_, D3dcompiler>, api: &'static str, (this, other): (ComObject, Va), same: impl Fn(&Resources, usize, u32) -> bool) -> Result<Reply, End> {
    let Piece::Type(mine) = piece(ctx, api, this.0)? else { return Err(unsupported(api, D3dcompilerCase::NotReflection)) };
    let Some(mine) = mine else { return Ok(Reply::Return(E_FAIL)) };
    if let Err(reply) = ctx.read_or_raise::<u32>(other)? {
        return Ok(reply);
    }
    let Some((_, _, other)) = kind(ctx, api, other.get())? else { return Ok(Reply::Return(S_FALSE)) };
    let (_, resources, _) = part(ctx, mine, |resources| &resources.types)?;
    Ok(Reply::Return(if same(resources, mine.index, other.at) { S_OK } else { S_FALSE }))
}

/// ID3D11ShaderReflectionType::IsEqual。
///
/// # 契約
/// - 拒む: 型のオブジェクトでないポインタなら `End`
/// - 後: 同じ記録の型なら S_OK、違えば S_FALSE、無い型の方法なら E_FAIL @test(sake::guests d3dreflectkin::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<D3dcompiler>, (ComObject, Va)) -> Result<Reply, End>)]
pub(in crate::d3dcompiler) fn type_is_equal(ctx: &mut Ctx<'_, '_, D3dcompiler>, args: (ComObject, Va)) -> Result<Reply, End> {
    compare(ctx, "ID3D11ShaderReflectionType::IsEqual", args, |resources, mine, at| resources.types.get(mine).is_some_and(|kind| kind.at == at))
}

/// ID3D11ShaderReflectionType::GetSubType。
///
/// # 契約
/// - 拒む: 型のオブジェクトでないポインタなら `End`
/// - 後: インターフェイスの変数の元の型。無ければ NULL、無い型なら自分 @test(sake::guests d3dreflectkin::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<D3dcompiler>, (ComObject,)) -> Result<Reply, End>)]
pub(in crate::d3dcompiler) fn type_get_sub_type(ctx: &mut Ctx<'_, '_, D3dcompiler>, (this,): (ComObject,)) -> Result<Reply, End> {
    let found = kind(ctx, "ID3D11ShaderReflectionType::GetSubType", this.0)?;
    Ok(Reply::Return(found.map(|(held, _, found)| related(held, found.under)).absent(Absent::Omitted, this.0)))
}

/// ID3D11ShaderReflectionType::GetBaseClass。
///
/// # 契約
/// - 拒む: 型のオブジェクトでないポインタなら `End`
/// - 後: 基のクラスの型。無ければ NULL、無い型なら自分 @test(sake::guests d3dreflectkin::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<D3dcompiler>, (ComObject,)) -> Result<Reply, End>)]
pub(in crate::d3dcompiler) fn type_get_base_class(ctx: &mut Ctx<'_, '_, D3dcompiler>, (this,): (ComObject,)) -> Result<Reply, End> {
    let found = kind(ctx, "ID3D11ShaderReflectionType::GetBaseClass", this.0)?;
    Ok(Reply::Return(found.map(|(held, _, found)| related(held, found.base)).absent(Absent::Omitted, this.0)))
}

/// 反映 `held` の、番号 `number` の型の番地。
pub(super) fn related(held: &Held, number: Option<usize>) -> u32 {
    match number.and_then(|number| held.owned.types.get(number)) {
        Some(&addr) => addr,
        None => 0,
    }
}

/// ID3D11ShaderReflectionType::GetNumInterfaces。
///
/// # 契約
/// - 拒む: 型のオブジェクトでないポインタなら `End`
/// - 後: 実装するインターフェイスの数。無い型なら 0 @test(sake::guests d3dreflectkin::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<D3dcompiler>, (ComObject,)) -> Result<Reply, End>)]
pub(in crate::d3dcompiler) fn type_get_num_interfaces(ctx: &mut Ctx<'_, '_, D3dcompiler>, (this,): (ComObject,)) -> Result<Reply, End> {
    let found = kind(ctx, "ID3D11ShaderReflectionType::GetNumInterfaces", this.0)?;
    Ok(Reply::Return(found.map(|(_, _, found)| found.interface_count).absent(Absent::Omitted, 0)))
}

/// ID3D11ShaderReflectionType::GetInterfaceByIndex。
///
/// # 契約
/// - 拒む: 型のオブジェクトでないポインタなら `End`
/// - 後: 番号の実装するインターフェイスの型。無ければ、無い型のオブジェクト @test(sake::guests d3dreflectkin::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<D3dcompiler>, (ComObject, Index)) -> Result<Reply, End>)]
pub(in crate::d3dcompiler) fn type_get_interface_by_index(ctx: &mut Ctx<'_, '_, D3dcompiler>, (this, index): (ComObject, Index)) -> Result<Reply, End> {
    let found = kind(ctx, "ID3D11ShaderReflectionType::GetInterfaceByIndex", this.0)?.and_then(|(held, _, found)| held.owned.types.get(*found.interfaces.get(host_len(index.0))?).copied());
    Nothing::or(ctx, found, |nothing| nothing.kind)
}

/// ID3D11ShaderReflectionType::IsOfType。
///
/// # 契約
/// - 拒む: 型のオブジェクトでないポインタなら `End`
/// - 後: 同じ記録の型か、その派生のクラスなら S_OK、違えば S_FALSE、無い型の方法なら E_FAIL @test(sake::guests d3dreflectkin::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<D3dcompiler>, (ComObject, Va)) -> Result<Reply, End>)]
pub(in crate::d3dcompiler) fn type_is_of_type(ctx: &mut Ctx<'_, '_, D3dcompiler>, args: (ComObject, Va)) -> Result<Reply, End> {
    compare(ctx, "ID3D11ShaderReflectionType::IsOfType", args, Resources::descends)
}

/// ID3D11ShaderReflectionType::ImplementsInterface。
///
/// # 契約
/// - 拒む: 型のオブジェクトでないポインタなら `End`
/// - 後: 自分か基のクラスがそのインターフェイスを実装するなら S_OK、違えば (自分自身のインターフェイスでも) S_FALSE、無い型の方法なら E_FAIL @test(sake::guests d3dreflectkin::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<D3dcompiler>, (ComObject, Va)) -> Result<Reply, End>)]
pub(in crate::d3dcompiler) fn type_implements_interface(ctx: &mut Ctx<'_, '_, D3dcompiler>, args: (ComObject, Va)) -> Result<Reply, End> {
    compare(ctx, "ID3D11ShaderReflectionType::ImplementsInterface", args, Resources::implements)
}
