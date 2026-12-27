//! ゲストのメモリの画像からの入口と、Ex の版の引数。

use super::*;

/// D3DXCreateTextureFromFileInMemory。
///
/// # 契約
/// - 拒む: 装置の方法の番地が読めなければ access violation
/// - 後: 装置が NULL なら D3DERR_INVALIDCALL。他は Ex の装置かを聞いてから読み込む @test(sake::guests d3dxtexfile::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 読むために借りる
#[flux_rs::spec(fn(&mut Ctx<D3dx9>, (ComObject, Va, Side, Va)) -> Result<Reply, End>)]
pub(super) fn from_memory(ctx: &mut Ctx<'_, '_, D3dx9>, (device, data, size, out): (ComObject, Va, Side, Va)) -> Result<Reply, End> {
    let ask = Ask { data, size: size.0.cast_unsigned(), ..Ask::plain(device.0, Source::Memory, out) };
    asking(ctx, ask)
}

/// D3DXCreateTextureFromFileInMemoryEx。
///
/// # 契約
/// - 拒む: 読めないデータと書けない出力先は access violation
/// - 後: [`start`] と同じ @test(sake::guests d3dxtexfile::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 読むために借りる
#[flux_rs::spec(fn(&mut Ctx<D3dx9>, (ComObject, Va, Side, Side, Side, Side, Flags, D3dFormat, ValueType, Flags, Flags, Color, Va, Va, Va)) -> Result<Reply, End>)]
pub(super) fn from_memory_ex(
    ctx: &mut Ctx<'_, '_, D3dx9>,
    (device, data, size, width, height, mips, usage, format, pool, filter, mip_filter, key, info, palette, out): (ComObject, Va, Side, Side, Side, Side, Flags, D3dFormat, ValueType, Flags, Flags, Color, Va, Va, Va),
) -> Result<Reply, End> {
    if device.0 == 0 {
        return Ok(Reply::Return(INVALIDCALL));
    }
    let ask = Ask {
        device: device.0,
        data,
        size: size.0.cast_unsigned(),
        width: width.0.cast_unsigned(),
        height: height.0.cast_unsigned(),
        mips: mips.0.cast_unsigned(),
        usage: usage.0,
        format: format.0,
        pool: pool.0,
        filter: filter.0,
        mip_filter: mip_filter.0,
        key: key.0,
        info,
        out,
        source: Source::Memory,
        palette,
        depth: 1,
        shape: Shape::Flat,
    };
    start(ctx, ask)
}

/// D3DXCreateCubeTextureFromFileInMemory。
///
/// # 契約
/// - 拒む: 装置の方法の番地が読めなければ access violation
/// - 後: [`asking`] @test(sake::guests d3dxtexcube::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 読むために借りる
#[flux_rs::spec(fn(&mut Ctx<D3dx9>, (ComObject, Va, Side, Va)) -> Result<Reply, End>)]
pub(super) fn cube_from_memory(ctx: &mut Ctx<'_, '_, D3dx9>, (device, data, size, out): (ComObject, Va, Side, Va)) -> Result<Reply, End> {
    let ask = Ask { data, size: size.0.cast_unsigned(), shape: Shape::Cube, ..Ask::plain(device.0, Source::Memory, out) };
    asking(ctx, ask)
}

/// D3DXCreateVolumeTextureFromFileInMemory。
///
/// # 契約
/// - 拒む: 装置の方法の番地が読めなければ access violation
/// - 後: [`asking`] @test(sake::guests d3dxtexcube::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 読むために借りる
#[flux_rs::spec(fn(&mut Ctx<D3dx9>, (ComObject, Va, Side, Va)) -> Result<Reply, End>)]
pub(super) fn volume_from_memory(ctx: &mut Ctx<'_, '_, D3dx9>, (device, data, size, out): (ComObject, Va, Side, Va)) -> Result<Reply, End> {
    let ask = Ask { data, size: size.0.cast_unsigned(), shape: Shape::Volume, ..Ask::plain(device.0, Source::Memory, out) };
    asking(ctx, ask)
}

/// メモリの画像の Ex の版: 装置が NULL なら D3DERR_INVALIDCALL。
pub(super) fn memory_ex(ctx: &mut Ctx<'_, '_, D3dx9>, (device, data, size): (ComObject, Va, Side), ask: Ask) -> Result<Reply, End> {
    if device.0 == 0 {
        return Ok(Reply::Return(INVALIDCALL));
    }
    start(ctx, Ask { data, size: size.0.cast_unsigned(), ..ask })
}

/// D3DXCreateCubeTextureFromFileInMemoryEx の引数。
pub(super) type CubeExArgs = (ComObject, Va, Side, Side, Side, Flags, D3dFormat, ValueType, Flags, Flags, Color, Va, Va, Va);

/// D3DXCreateCubeTextureFromFileInMemoryEx。
///
/// # 契約
/// - 拒む: 読めないデータと書けない出力先は access violation
/// - 後: [`start`] @test(sake::guests d3dxtexcube::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 読むために借りる
#[flux_rs::spec(fn(&mut Ctx<D3dx9>, CubeExArgs) -> Result<Reply, End>)]
pub(super) fn cube_from_memory_ex(ctx: &mut Ctx<'_, '_, D3dx9>, (device, data, size, edge, mips, usage, format, pool, filter, mip_filter, key, info, palette, out): CubeExArgs) -> Result<Reply, End> {
    memory_ex(ctx, (device, data, size), wished(Ask::plain(device.0, Source::Memory, out), Dims::Cube(edge), (mips, usage, format, pool, filter, mip_filter, key, info, palette)))
}

/// D3DXCreateVolumeTextureFromFileInMemoryEx の引数。
pub(super) type VolumeExArgs = (ComObject, Va, Side, Side, Side, Side, Side, Flags, D3dFormat, ValueType, Flags, Flags, Color, Va, Va, Va);

/// D3DXCreateVolumeTextureFromFileInMemoryEx。
///
/// # 契約
/// - 拒む: 読めないデータと書けない出力先は access violation
/// - 後: [`start`] @test(sake::guests d3dxtexcube::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 読むために借りる
#[flux_rs::spec(fn(&mut Ctx<D3dx9>, VolumeExArgs) -> Result<Reply, End>)]
pub(super) fn volume_from_memory_ex(ctx: &mut Ctx<'_, '_, D3dx9>, (device, data, size, width, height, depth, mips, usage, format, pool, filter, mip_filter, key, info, palette, out): VolumeExArgs) -> Result<Reply, End> {
    memory_ex(ctx, (device, data, size), wished(Ask::plain(device.0, Source::Memory, out), Dims::Volume(width, height, depth), (mips, usage, format, pool, filter, mip_filter, key, info, palette)))
}

/// Ex でない版。装置が NULL でなければ、Ex の装置かを聞いてから画像を読む。
pub(super) fn asking(ctx: &mut Ctx<'_, '_, D3dx9>, ask: Ask) -> Result<Reply, End> {
    if ask.device == 0 {
        return Ok(Reply::Return(INVALIDCALL));
    }
    let job = Job { ask, made: Made { target: 0, staging: 0, width: 0, height: 0, mips: 0, format: 0, depth: 1 }, surface: Surface::default(), upper: Surface::default(), level: 0, levels: 0, answer: 0, step: Step::Pool, face: 0, loaded: 0 };
    invoke(ctx, ask.device, QUERY_INTERFACE, vec![Arg::Block(DEVICE9EX.to_vec()), Arg::Block(vec![0; 4])], job)
}

/// D3DXCreateTextureFromFileA。
///
/// # 契約
/// - 拒む: 装置の方法の番地が読めなければ access violation
/// - 後: [`asking`] @test(sake::guests d3dxtexpath::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 読むために借りる
#[flux_rs::spec(fn(&mut Ctx<D3dx9>, (ComObject, Va, Va)) -> Result<Reply, End>)]
pub(super) fn from_file_a(ctx: &mut Ctx<'_, '_, D3dx9>, (device, path, out): (ComObject, Va, Va)) -> Result<Reply, End> {
    asking(ctx, Ask::plain(device.0, Source::Ansi(path), out))
}

/// D3DXCreateTextureFromFileW。
///
/// # 契約
/// - 拒む: 装置の方法の番地が読めなければ access violation
/// - 後: [`asking`] @test(sake::guests d3dxtexpath::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 読むために借りる
#[flux_rs::spec(fn(&mut Ctx<D3dx9>, (ComObject, Va, Va)) -> Result<Reply, End>)]
pub(super) fn from_file_w(ctx: &mut Ctx<'_, '_, D3dx9>, (device, path, out): (ComObject, Va, Va)) -> Result<Reply, End> {
    asking(ctx, Ask::plain(device.0, Source::Wide(path), out))
}

/// D3DXCreateTextureFromResourceA。
///
/// # 契約
/// - 拒む: 装置の方法の番地が読めなければ access violation
/// - 後: [`asking`] @test(sake::guests d3dxtexres::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 読むために借りる
#[flux_rs::spec(fn(&mut Ctx<D3dx9>, (ComObject, Hinstance, Va, Va)) -> Result<Reply, End>)]
pub(super) fn from_resource_a(ctx: &mut Ctx<'_, '_, D3dx9>, (device, module, name, out): (ComObject, Hinstance, Va, Va)) -> Result<Reply, End> {
    asking(ctx, Ask::plain(device.0, Source::ResourceAnsi(ResourceName { module: module.0, name }), out))
}

/// D3DXCreateTextureFromResourceW。
///
/// # 契約
/// - 拒む: 装置の方法の番地が読めなければ access violation
/// - 後: [`asking`] @test(sake::guests d3dxtexres::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 読むために借りる
#[flux_rs::spec(fn(&mut Ctx<D3dx9>, (ComObject, Hinstance, Va, Va)) -> Result<Reply, End>)]
pub(super) fn from_resource_w(ctx: &mut Ctx<'_, '_, D3dx9>, (device, module, name, out): (ComObject, Hinstance, Va, Va)) -> Result<Reply, End> {
    asking(ctx, Ask::plain(device.0, Source::ResourceWide(ResourceName { module: module.0, name }), out))
}

/// Ex の版の、大きさの後から出力先の前までの引数。
pub(super) type Wishes = (Side, Flags, D3dFormat, ValueType, Flags, Flags, Color, Va, Va);

/// 頼まれた大きさと、作るテクスチャの形。
#[derive(Clone, Copy)]
pub(super) enum Dims {
    /// 幅と高さ。
    Flat(Side, Side),
    /// 立方体の一辺。
    Cube(Side),
    /// 幅と高さと奥行き。
    Volume(Side, Side, Side),
}

/// `ask` に大きさ `dims` と Ex の版の引数 `wishes` を入れる。
pub(super) const fn wished(ask: Ask, dims: Dims, (mips, usage, format, pool, filter, mip_filter, key, info, palette): Wishes) -> Ask {
    let ask = Ask { mips: mips.0.cast_unsigned(), usage: usage.0, format: format.0, pool: pool.0, filter: filter.0, mip_filter: mip_filter.0, key: key.0, info, palette, ..ask };
    match dims {
        Dims::Flat(width, height) => Ask { width: width.0.cast_unsigned(), height: height.0.cast_unsigned(), ..ask },
        Dims::Cube(edge) => Ask { width: edge.0.cast_unsigned(), height: edge.0.cast_unsigned(), shape: Shape::Cube, ..ask },
        Dims::Volume(width, height, depth) => Ask { width: width.0.cast_unsigned(), height: height.0.cast_unsigned(), depth: depth.0.cast_unsigned(), shape: Shape::Volume, ..ask },
    }
}

/// Ex の版: 装置が NULL なら D3DERR_INVALIDCALL。
pub(super) fn extended(ctx: &mut Ctx<'_, '_, D3dx9>, ask: Ask) -> Result<Reply, End> {
    if ask.device == 0 {
        return Ok(Reply::Return(INVALIDCALL));
    }
    begin(ctx, ask)
}

/// 資源の名前の出所。
pub(super) fn resource(source: fn(ResourceName) -> Source, module: Hinstance, name: Va) -> Source {
    source(ResourceName { module: module.0, name })
}

/// Ex のファイルの版の引数。
pub(super) type ExArgs = (ComObject, Va, Side, Side, Side, Flags, D3dFormat, ValueType, Flags, Flags, Color, Va, Va, Va);

/// D3DXCreateTextureFromFileExA と W の共通。
pub(super) fn file_ex(ctx: &mut Ctx<'_, '_, D3dx9>, source: fn(Va) -> Source, (device, path, width, height, mips, usage, format, pool, filter, mip_filter, key, info, palette, out): ExArgs) -> Result<Reply, End> {
    extended(ctx, wished(Ask::plain(device.0, source(path), out), Dims::Flat(width, height), (mips, usage, format, pool, filter, mip_filter, key, info, palette)))
}

/// Ex の資源の版の引数。
pub(super) type ResourceArgs = (ComObject, Hinstance, Va, Side, Side, Side, Flags, D3dFormat, ValueType, Flags, Flags, Color, Va, Va, Va);

/// D3DXCreateTextureFromResourceExA と W の共通。
pub(super) fn resource_ex(ctx: &mut Ctx<'_, '_, D3dx9>, source: fn(ResourceName) -> Source, (device, module, name, width, height, mips, usage, format, pool, filter, mip_filter, key, info, palette, out): ResourceArgs) -> Result<Reply, End> {
    extended(ctx, wished(Ask::plain(device.0, resource(source, module, name), out), Dims::Flat(width, height), (mips, usage, format, pool, filter, mip_filter, key, info, palette)))
}

/// 立方体の Ex のファイルの版の引数。
pub(super) type CubeFileArgs = (ComObject, Va, Side, Side, Flags, D3dFormat, ValueType, Flags, Flags, Color, Va, Va, Va);

/// D3DXCreateCubeTextureFromFileExA と W の共通。
pub(super) fn cube_file_ex(ctx: &mut Ctx<'_, '_, D3dx9>, source: fn(Va) -> Source, (device, path, edge, mips, usage, format, pool, filter, mip_filter, key, info, palette, out): CubeFileArgs) -> Result<Reply, End> {
    extended(ctx, wished(Ask::plain(device.0, source(path), out), Dims::Cube(edge), (mips, usage, format, pool, filter, mip_filter, key, info, palette)))
}

/// 立方体の Ex の資源の版の引数。
pub(super) type CubeResourceArgs = (ComObject, Hinstance, Va, Side, Side, Flags, D3dFormat, ValueType, Flags, Flags, Color, Va, Va, Va);

/// D3DXCreateCubeTextureFromResourceExA と W の共通。
pub(super) fn cube_resource_ex(ctx: &mut Ctx<'_, '_, D3dx9>, source: fn(ResourceName) -> Source, (device, module, name, edge, mips, usage, format, pool, filter, mip_filter, key, info, palette, out): CubeResourceArgs) -> Result<Reply, End> {
    extended(ctx, wished(Ask::plain(device.0, resource(source, module, name), out), Dims::Cube(edge), (mips, usage, format, pool, filter, mip_filter, key, info, palette)))
}

/// 立体の Ex のファイルの版の引数。
pub(super) type VolumeFileArgs = (ComObject, Va, Side, Side, Side, Side, Flags, D3dFormat, ValueType, Flags, Flags, Color, Va, Va, Va);

/// D3DXCreateVolumeTextureFromFileExA と W の共通。
pub(super) fn volume_file_ex(ctx: &mut Ctx<'_, '_, D3dx9>, source: fn(Va) -> Source, (device, path, width, height, depth, mips, usage, format, pool, filter, mip_filter, key, info, palette, out): VolumeFileArgs) -> Result<Reply, End> {
    extended(ctx, wished(Ask::plain(device.0, source(path), out), Dims::Volume(width, height, depth), (mips, usage, format, pool, filter, mip_filter, key, info, palette)))
}

/// 立体の Ex の資源の版の引数。
pub(super) type VolumeResourceArgs = (ComObject, Hinstance, Va, Side, Side, Side, Side, Flags, D3dFormat, ValueType, Flags, Flags, Color, Va, Va, Va);

/// D3DXCreateVolumeTextureFromResourceExA と W の共通。
pub(super) fn volume_resource_ex(ctx: &mut Ctx<'_, '_, D3dx9>, source: fn(ResourceName) -> Source, (device, module, name, width, height, depth, mips, usage, format, pool, filter, mip_filter, key, info, palette, out): VolumeResourceArgs) -> Result<Reply, End> {
    extended(ctx, wished(Ask::plain(device.0, resource(source, module, name), out), Dims::Volume(width, height, depth), (mips, usage, format, pool, filter, mip_filter, key, info, palette)))
}
