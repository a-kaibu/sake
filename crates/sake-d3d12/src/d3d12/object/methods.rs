//! COM のオブジェクトの作り方と IUnknown。
use super::*;

/// 参照 1 の `kind` のオブジェクトを作る。
///
/// # 契約
/// - 拒む: 区画を取れなければ `End`
/// - 後: 新しいオブジェクトの始めのポインタの番地。全てのポインタから引ける @test(sake::guests d3d12dev::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<D3d12>, Kind, Option<Described>) -> Result<u32, End>)]
pub(in crate::d3d12) fn create(ctx: &mut Ctx<'_, '_, D3d12>, kind: Kind, described: Option<Described>) -> Result<u32, End> {
    let mut faces = [0; FACES];
    for (slot, face) in faces.iter_mut().zip(kind.faces()) {
        *slot = ctx.com_object(face.interface)?;
    }
    let [first, ..] = faces;
    for at in faces {
        if at != 0 {
            ctx.dll_mut().faces.insert(at, first);
        }
    }
    ctx.dll_mut().objects.counted_insert(first, Object { kind, faces, described, removed: false });
    Ok(first)
}

/// `this` を持つオブジェクトの始めのポインタと中身。
///
/// # 契約
/// - 拒む: 生きているオブジェクトのポインタでなければ `End`
/// - 後: 覚えている中身 @test(sake::guests d3d12dev::the_default_host_matches_windows)
pub(in crate::d3d12) fn owner(ctx: &Ctx<'_, '_, D3d12>, api: &'static str, this: u32) -> Result<(u32, Object), End> {
    let dll = ctx.dll();
    let first = *dll.faces.get(&this).ok_or(unsupported(api, D3d12Case::NotDirect3dObject))?;
    let object = dll.objects.counted_value(first).ok_or(unsupported(api, D3d12Case::NotDirect3dObject))?;
    Ok((first, object))
}

/// オブジェクト `first` の `iid` のポインタを、参照を増やして `out` に書く。
///
/// # 契約
/// - 前: `first` は生きているオブジェクトの始めのポインタで、`object` はその中身 @caller
/// - 拒む: 出力先に書けなければ access violation
/// - 後: 答える IID なら参照を一つ増やしてポインタを書き S_OK。答えなければ [`Kind::clears_refused`] の通りで E_NOINTERFACE @test(sake::guests d3d12dev::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<D3d12>, u32, &Object, &[u8; 16], Va) -> Result<Reply, End>)]
pub(in crate::d3d12) fn hand(ctx: &mut Ctx<'_, '_, D3d12>, first: u32, object: &Object, iid: &[u8; 16], out: Va) -> Result<Reply, End> {
    let found = object.kind.answering(iid).and_then(|face| object.faces.get(face).copied());
    let (pointer, result) = match found {
        Some(pointer) => {
            ctx.dll_mut().objects.counted_add(first)?;
            (pointer, S_OK)
        }
        None if object.kind.clears_refused() => (0, E_NOINTERFACE),
        None => return Ok(Reply::Return(E_NOINTERFACE)),
    };
    Ok(match ctx.write_or_raise(out, &pointer.to_le_bytes())? {
        Ok(()) => Reply::Return(result),
        Err(reply) => reply,
    })
}

/// オブジェクト `first` の参照を一つ減らし、0 になれば消す。
///
/// # 契約
/// - 前: `first` は生きているオブジェクトの始めのポインタ @caller
/// - 拒む: 区画かブロックを空けられなければ `End`
/// - 後: 残りの数。0 なら全てのポインタの区画と読み手の記述を空け、最後の装置なら最後のエラーは ERROR_NOT_LOCKED、他の装置が生きているか他の種類なら最後のエラーを変えない @test(sake::guests d3d12given::the_default_host_matches_windows) @test(sake::guests d3d12back::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<D3d12>, u32) -> Result<u32, End>)]
pub(in crate::d3d12) fn drop_one(ctx: &mut Ctx<'_, '_, D3d12>, first: u32) -> Result<u32, End> {
    let (left, last) = ctx.dll_mut().objects.counted_release(first)?;
    let Some(object) = last else { return Ok(left) };
    if let Some(adapter) = ctx.dll().adapter_of(first) {
        *ctx.dll_mut().device_mut(adapter) = None;
        if ctx.dll().devices().iter().all(Option::is_none) {
            ctx.set_last_error(WinError::NOT_LOCKED)?;
        }
    }
    if let Some(described) = object.described {
        ctx.heap_return(described.block, "根の署名の記述のブロック")?;
    }
    for at in object.faces {
        if at != 0 {
            ctx.dll_mut().faces.remove(&at);
            ctx.free_com_object(at)?;
        }
    }
    Ok(0)
}

/// ID3D12Object::QueryInterface — d3d12.dll のどのオブジェクトの照会も。
///
/// # 契約
/// - 拒む: オブジェクトでないポインタなら `End`。IID を読めないか出力先に書けなければ access violation
/// - 後: [`hand`] の答え。NULL の出力先は [`Kind::refuses_null_out`] の答え。最後のエラーは変えない @test(sake::guests d3d12dev::the_default_host_matches_windows) @test(sake::guests d3d12back::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<D3d12>, (ComObject, Va, Va)) -> Result<Reply, End>)]
pub(in crate::d3d12) fn query_interface(ctx: &mut Ctx<'_, '_, D3d12>, (this, iid, out): (ComObject, Va, Va)) -> Result<Reply, End> {
    const API: &str = "ID3D12Object::QueryInterface";
    let (first, object) = owner(ctx, API, this.0)?;
    if out.get() == 0
        && let Some(refused) = object.kind.refuses_null_out()
    {
        return Ok(Reply::Return(refused));
    }
    match ctx.read_or_raise::<[u8; 16]>(iid)? {
        Ok(wanted) => hand(ctx, first, &object, &wanted, out),
        Err(reply) => Ok(reply),
    }
}

/// ID3D12Object::AddRef — d3d12.dll のどのオブジェクトも。
///
/// # 契約
/// - 拒む: オブジェクトでないポインタなら `End`。数があふれれば `Limit`
/// - 後: オブジェクトの参照を一つ増やし、増やした後の数。最後のエラーは変えない @test(sake::guests d3d12dev::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<D3d12>, (ComObject,)) -> Result<Reply, End>)]
pub(in crate::d3d12) fn add_ref(ctx: &mut Ctx<'_, '_, D3d12>, (this,): (ComObject,)) -> Result<Reply, End> {
    let (first, _) = owner(ctx, "ID3D12Object::AddRef", this.0)?;
    Ok(Reply::Return(ctx.dll_mut().objects.counted_add(first)?))
}

/// ID3D12Object::Release — d3d12.dll のどのオブジェクトも。
///
/// # 契約
/// - 拒む: オブジェクトでないポインタなら `End`
/// - 後: [`drop_one`] の残りと最後のエラー @test(sake::guests d3d12dev::the_default_host_matches_windows) @test(sake::guests d3d12back::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<D3d12>, (ComObject,)) -> Result<Reply, End>)]
pub(in crate::d3d12) fn release(ctx: &mut Ctx<'_, '_, D3d12>, (this,): (ComObject,)) -> Result<Reply, End> {
    let (first, _) = owner(ctx, "ID3D12Object::Release", this.0)?;
    Ok(Reply::Return(drop_one(ctx, first)?))
}
