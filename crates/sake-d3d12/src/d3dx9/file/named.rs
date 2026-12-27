//! ファイル名と資源からの入口。

use super::*;

/// D3DXCreateTextureFromResourceExA。
///
/// # 契約
/// - 拒む: 装置の方法の番地が読めなければ access violation
/// - 後: [`begin`] @test(sake::guests d3dxtexres::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 読むために借りる
#[flux_rs::spec(fn(&mut Ctx<D3dx9>, ResourceArgs) -> Result<Reply, End>)]
pub(super) fn from_resource_ex_a(ctx: &mut Ctx<'_, '_, D3dx9>, args: ResourceArgs) -> Result<Reply, End> {
    resource_ex(ctx, Source::ResourceAnsi, args)
}

/// D3DXCreateTextureFromResourceExW。
///
/// # 契約
/// - 拒む: 装置の方法の番地が読めなければ access violation
/// - 後: [`begin`] @test(sake::guests d3dxtexres::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 読むために借りる
#[flux_rs::spec(fn(&mut Ctx<D3dx9>, ResourceArgs) -> Result<Reply, End>)]
pub(super) fn from_resource_ex_w(ctx: &mut Ctx<'_, '_, D3dx9>, args: ResourceArgs) -> Result<Reply, End> {
    resource_ex(ctx, Source::ResourceWide, args)
}

/// D3DXCreateTextureFromFileExA。
///
/// # 契約
/// - 拒む: 読めない名前は access violation
/// - 後: [`begin`] @test(sake::guests d3dxtexpath::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — ファイルを開いた後で止まる
#[flux_rs::spec(fn(&mut Ctx<D3dx9>, ExArgs) -> Result<Reply, End>)]
pub(super) fn from_file_ex_a(ctx: &mut Ctx<'_, '_, D3dx9>, args: ExArgs) -> Result<Reply, End> {
    file_ex(ctx, Source::Ansi, args)
}

/// D3DXCreateTextureFromFileExW。
///
/// # 契約
/// - 拒む: 読めない名前は access violation
/// - 後: [`begin`] @test(sake::guests d3dxtexpath::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — ファイルを開いた後で止まる
#[flux_rs::spec(fn(&mut Ctx<D3dx9>, ExArgs) -> Result<Reply, End>)]
pub(super) fn from_file_ex_w(ctx: &mut Ctx<'_, '_, D3dx9>, args: ExArgs) -> Result<Reply, End> {
    file_ex(ctx, Source::Wide, args)
}

/// D3DXCreateCubeTextureFromFileA。
///
/// # 契約
/// - 拒む: 装置の方法の番地が読めなければ access violation
/// - 後: [`asking`] @test(sake::guests d3dxcubepath::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 読むために借りる
#[flux_rs::spec(fn(&mut Ctx<D3dx9>, (ComObject, Va, Va)) -> Result<Reply, End>)]
pub(super) fn cube_from_file_a(ctx: &mut Ctx<'_, '_, D3dx9>, (device, path, out): (ComObject, Va, Va)) -> Result<Reply, End> {
    asking(ctx, Ask { shape: Shape::Cube, ..Ask::plain(device.0, Source::Ansi(path), out) })
}

/// D3DXCreateCubeTextureFromResourceA。
///
/// # 契約
/// - 拒む: 装置の方法の番地が読めなければ access violation
/// - 後: [`asking`] @test(sake::guests d3dxcubepath::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 読むために借りる
#[flux_rs::spec(fn(&mut Ctx<D3dx9>, (ComObject, Hinstance, Va, Va)) -> Result<Reply, End>)]
pub(super) fn cube_from_resource_a(ctx: &mut Ctx<'_, '_, D3dx9>, (device, module, name, out): (ComObject, Hinstance, Va, Va)) -> Result<Reply, End> {
    asking(ctx, Ask { shape: Shape::Cube, ..Ask::plain(device.0, Source::ResourceAnsi(ResourceName { module: module.0, name }), out) })
}

/// D3DXCreateCubeTextureFromFileExA。
///
/// # 契約
/// - 拒む: 読めない名前は access violation
/// - 後: [`begin`] @test(sake::guests d3dxcubepath::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 読むために借りる
#[flux_rs::spec(fn(&mut Ctx<D3dx9>, CubeFileArgs) -> Result<Reply, End>)]
pub(super) fn cube_from_file_ex_a(ctx: &mut Ctx<'_, '_, D3dx9>, args: CubeFileArgs) -> Result<Reply, End> {
    cube_file_ex(ctx, Source::Ansi, args)
}

/// D3DXCreateCubeTextureFromResourceExA。
///
/// # 契約
/// - 拒む: 装置の方法の番地が読めなければ access violation
/// - 後: [`begin`] @test(sake::guests d3dxcubepath::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 読むために借りる
#[flux_rs::spec(fn(&mut Ctx<D3dx9>, CubeResourceArgs) -> Result<Reply, End>)]
pub(super) fn cube_from_resource_ex_a(ctx: &mut Ctx<'_, '_, D3dx9>, args: CubeResourceArgs) -> Result<Reply, End> {
    cube_resource_ex(ctx, Source::ResourceAnsi, args)
}

/// D3DXCreateCubeTextureFromFileW。
///
/// # 契約
/// - 拒む: 装置の方法の番地が読めなければ access violation
/// - 後: [`asking`] @test(sake::guests d3dxcubepath::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 読むために借りる
#[flux_rs::spec(fn(&mut Ctx<D3dx9>, (ComObject, Va, Va)) -> Result<Reply, End>)]
pub(super) fn cube_from_file_w(ctx: &mut Ctx<'_, '_, D3dx9>, (device, path, out): (ComObject, Va, Va)) -> Result<Reply, End> {
    asking(ctx, Ask { shape: Shape::Cube, ..Ask::plain(device.0, Source::Wide(path), out) })
}

/// D3DXCreateCubeTextureFromResourceW。
///
/// # 契約
/// - 拒む: 装置の方法の番地が読めなければ access violation
/// - 後: [`asking`] @test(sake::guests d3dxcubepath::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 読むために借りる
#[flux_rs::spec(fn(&mut Ctx<D3dx9>, (ComObject, Hinstance, Va, Va)) -> Result<Reply, End>)]
pub(super) fn cube_from_resource_w(ctx: &mut Ctx<'_, '_, D3dx9>, (device, module, name, out): (ComObject, Hinstance, Va, Va)) -> Result<Reply, End> {
    asking(ctx, Ask { shape: Shape::Cube, ..Ask::plain(device.0, Source::ResourceWide(ResourceName { module: module.0, name }), out) })
}

/// D3DXCreateCubeTextureFromFileExW。
///
/// # 契約
/// - 拒む: 読めない名前は access violation
/// - 後: [`begin`] @test(sake::guests d3dxcubepath::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 読むために借りる
#[flux_rs::spec(fn(&mut Ctx<D3dx9>, CubeFileArgs) -> Result<Reply, End>)]
pub(super) fn cube_from_file_ex_w(ctx: &mut Ctx<'_, '_, D3dx9>, args: CubeFileArgs) -> Result<Reply, End> {
    cube_file_ex(ctx, Source::Wide, args)
}

/// D3DXCreateCubeTextureFromResourceExW。
///
/// # 契約
/// - 拒む: 装置の方法の番地が読めなければ access violation
/// - 後: [`begin`] @test(sake::guests d3dxcubepath::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 読むために借りる
#[flux_rs::spec(fn(&mut Ctx<D3dx9>, CubeResourceArgs) -> Result<Reply, End>)]
pub(super) fn cube_from_resource_ex_w(ctx: &mut Ctx<'_, '_, D3dx9>, args: CubeResourceArgs) -> Result<Reply, End> {
    cube_resource_ex(ctx, Source::ResourceWide, args)
}

/// D3DXCreateVolumeTextureFromFileA。
///
/// # 契約
/// - 拒む: 装置の方法の番地が読めなければ access violation
/// - 後: [`asking`] @test(sake::guests d3dxcubepath::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 読むために借りる
#[flux_rs::spec(fn(&mut Ctx<D3dx9>, (ComObject, Va, Va)) -> Result<Reply, End>)]
pub(super) fn volume_from_file_a(ctx: &mut Ctx<'_, '_, D3dx9>, (device, path, out): (ComObject, Va, Va)) -> Result<Reply, End> {
    asking(ctx, Ask { shape: Shape::Volume, ..Ask::plain(device.0, Source::Ansi(path), out) })
}

/// D3DXCreateVolumeTextureFromResourceA。
///
/// # 契約
/// - 拒む: 装置の方法の番地が読めなければ access violation
/// - 後: [`asking`] @test(sake::guests d3dxcubepath::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 読むために借りる
#[flux_rs::spec(fn(&mut Ctx<D3dx9>, (ComObject, Hinstance, Va, Va)) -> Result<Reply, End>)]
pub(super) fn volume_from_resource_a(ctx: &mut Ctx<'_, '_, D3dx9>, (device, module, name, out): (ComObject, Hinstance, Va, Va)) -> Result<Reply, End> {
    asking(ctx, Ask { shape: Shape::Volume, ..Ask::plain(device.0, Source::ResourceAnsi(ResourceName { module: module.0, name }), out) })
}

/// D3DXCreateVolumeTextureFromFileExA。
///
/// # 契約
/// - 拒む: 読めない名前は access violation
/// - 後: [`begin`] @test(sake::guests d3dxcubepath::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 読むために借りる
#[flux_rs::spec(fn(&mut Ctx<D3dx9>, VolumeFileArgs) -> Result<Reply, End>)]
pub(super) fn volume_from_file_ex_a(ctx: &mut Ctx<'_, '_, D3dx9>, args: VolumeFileArgs) -> Result<Reply, End> {
    volume_file_ex(ctx, Source::Ansi, args)
}

/// D3DXCreateVolumeTextureFromResourceExA。
///
/// # 契約
/// - 拒む: 装置の方法の番地が読めなければ access violation
/// - 後: [`begin`] @test(sake::guests d3dxcubepath::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 読むために借りる
#[flux_rs::spec(fn(&mut Ctx<D3dx9>, VolumeResourceArgs) -> Result<Reply, End>)]
pub(super) fn volume_from_resource_ex_a(ctx: &mut Ctx<'_, '_, D3dx9>, args: VolumeResourceArgs) -> Result<Reply, End> {
    volume_resource_ex(ctx, Source::ResourceAnsi, args)
}

/// D3DXCreateVolumeTextureFromFileW。
///
/// # 契約
/// - 拒む: 装置の方法の番地が読めなければ access violation
/// - 後: [`asking`] @test(sake::guests d3dxcubepath::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 読むために借りる
#[flux_rs::spec(fn(&mut Ctx<D3dx9>, (ComObject, Va, Va)) -> Result<Reply, End>)]
pub(super) fn volume_from_file_w(ctx: &mut Ctx<'_, '_, D3dx9>, (device, path, out): (ComObject, Va, Va)) -> Result<Reply, End> {
    asking(ctx, Ask { shape: Shape::Volume, ..Ask::plain(device.0, Source::Wide(path), out) })
}

/// D3DXCreateVolumeTextureFromResourceW。
///
/// # 契約
/// - 拒む: 装置の方法の番地が読めなければ access violation
/// - 後: [`asking`] @test(sake::guests d3dxcubepath::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 読むために借りる
#[flux_rs::spec(fn(&mut Ctx<D3dx9>, (ComObject, Hinstance, Va, Va)) -> Result<Reply, End>)]
pub(super) fn volume_from_resource_w(ctx: &mut Ctx<'_, '_, D3dx9>, (device, module, name, out): (ComObject, Hinstance, Va, Va)) -> Result<Reply, End> {
    asking(ctx, Ask { shape: Shape::Volume, ..Ask::plain(device.0, Source::ResourceWide(ResourceName { module: module.0, name }), out) })
}

/// D3DXCreateVolumeTextureFromFileExW。
///
/// # 契約
/// - 拒む: 読めない名前は access violation
/// - 後: [`begin`] @test(sake::guests d3dxcubepath::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 読むために借りる
#[flux_rs::spec(fn(&mut Ctx<D3dx9>, VolumeFileArgs) -> Result<Reply, End>)]
pub(super) fn volume_from_file_ex_w(ctx: &mut Ctx<'_, '_, D3dx9>, args: VolumeFileArgs) -> Result<Reply, End> {
    volume_file_ex(ctx, Source::Wide, args)
}

/// D3DXCreateVolumeTextureFromResourceExW。
///
/// # 契約
/// - 拒む: 装置の方法の番地が読めなければ access violation
/// - 後: [`begin`] @test(sake::guests d3dxcubepath::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 読むために借りる
#[flux_rs::spec(fn(&mut Ctx<D3dx9>, VolumeResourceArgs) -> Result<Reply, End>)]
pub(super) fn volume_from_resource_ex_w(ctx: &mut Ctx<'_, '_, D3dx9>, args: VolumeResourceArgs) -> Result<Reply, End> {
    volume_resource_ex(ctx, Source::ResourceWide, args)
}
