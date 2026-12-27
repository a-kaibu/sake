//! D3DXCheckVersion と、装置のプロファイルの名前の関数。
//!
//! 名前は装置の GetDeviceCaps の答えで決まる。装置はゲストの書いたオブジェクトかもしれないので、Windows と同じく仮想関数の表の
//! GetDeviceCaps を呼ぶ。名前を決める規則は [`sake_d3dx9_core::profile`] にある。

use sake::end::End;
use sake::guest::Va;
use sake::win::Reply;
use sake::win::api::{Api, api};
use sake::win::args::{ComObject, Revision};
use sake::win::callback::Arg;
use sake::win::ctx::Ctx;
use sake::win::leaf;
use sake::win::state;
use sake_d3dx9_core::address::Stride;
use sake_d3dx9_core::profile::{self as rules, CAPS_WORDS, Kind, Profile};
use sake_save::Save;

use super::{D3dx9, load, file, texture, fill, from_surface, save, constants};

/// D3DCAPS9 のバイト数。
const CAPS_BYTES: usize = CAPS_WORDS * 4;

/// 実装している d3dx9 の関数。
pub static APIS: [Api; 3] = [
    api!(D3dx9, "D3DXCheckVersion", check_version),
    api!(D3dx9, "D3DXGetPixelShaderProfile", pixel_profile),
    api!(D3dx9, "D3DXGetVertexShaderProfile", vertex_profile),
];

/// IDirect3DDevice9 の表の GetDeviceCaps の欄。
const GET_DEVICE_CAPS: u32 = 7;
/// 名前一つの置き場のバイト数 (6 文字と 0 と詰め物)。
const NAME_STRIDE: u32 = 8;

/// 装置の方法を呼んだ後の続き: どの頼みの途中か。
#[derive(Clone, Debug, PartialEq, Eq, Save)]
pub enum Asked {
    /// 頂点シェーダー。
    #[save(1)]
    Vertex,
    /// 画素シェーダー。
    #[save(2)]
    Pixel,
    /// テクスチャの要件を調べるか、作る頼み。
    #[save(3)]
    Texture(#[save(1)] texture::Job),
    /// 面に画素を読み込む頼み。
    #[save(4)]
    Load(#[save(1)] load::Job),
    /// ファイルからテクスチャを作る頼み。
    #[save(5)]
    File(#[save(1)] file::Job),
    /// テクスチャを関数で塗る頼み。
    #[save(6)]
    Fill(#[save(1)] fill::Job),
    /// 画素を画像ファイルにする頼み。
    #[save(7)]
    Save(#[save(1)] save::Job),
    /// 面から面へ読み込む頼み。
    #[save(8)]
    Surface(#[save(1)] from_surface::Step),
    /// 定数の値を装置へ書く頼み。
    #[save(9)]
    Constants(#[save(1)] constants::set::Job),
}

/// D3DXCheckVersion。
///
/// # 契約
/// - 後: 版がこの DLL の版なら TRUE、違えば FALSE @test(sake::guests d3dxprofile::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<D3dx9>, (Revision, Revision)) -> Result<Reply, End>)]
fn check_version(_: &mut Ctx<'_, '_, D3dx9>, (d3d, d3dx): (Revision, Revision)) -> Result<Reply, End> {
    Ok(Reply::Return(u32::from(rules::sdk_matches(rules::Versions { d3d: d3d.0, d3dx: d3dx.0 }))))
}

/// D3DXGetVertexShaderProfile。
///
/// # 契約
/// - 拒む: [`ask`] と同じ
/// - 後: [`ask`] と同じ @test(sake::guests d3dxprofile::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 読むために借りる
#[flux_rs::spec(fn(&mut Ctx<D3dx9>, (ComObject,)) -> Result<Reply, End>)]
fn vertex_profile(ctx: &mut Ctx<'_, '_, D3dx9>, (device,): (ComObject,)) -> Result<Reply, End> {
    ask(ctx, device, Asked::Vertex)
}

/// D3DXGetPixelShaderProfile。
///
/// # 契約
/// - 拒む: [`ask`] と同じ
/// - 後: [`ask`] と同じ @test(sake::guests d3dxprofile::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 読むために借りる
#[flux_rs::spec(fn(&mut Ctx<D3dx9>, (ComObject,)) -> Result<Reply, End>)]
fn pixel_profile(ctx: &mut Ctx<'_, '_, D3dx9>, (device,): (ComObject,)) -> Result<Reply, End> {
    ask(ctx, device, Asked::Pixel)
}

/// `device` の GetDeviceCaps を呼び、戻ったら [`returned`] を続ける。
///
/// # 契約
/// - 拒む: 方法の番地を読めなければ access violation
/// - 後: 装置が NULL なら NULL を返す。他は GetDeviceCaps の呼び出し @test(sake::guests d3dxprofile::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 読むために借りる
#[flux_rs::spec(fn(&mut Ctx<D3dx9>, ComObject, Asked) -> Result<Reply, End>)]
fn ask(ctx: &mut Ctx<'_, '_, D3dx9>, device: ComObject, asked: Asked) -> Result<Reply, End> {
    if device.0 == 0 {
        return Ok(Reply::Return(0));
    }
    let target = match ctx.method_at(device, GET_DEVICE_CAPS)? {
        Ok(target) => target,
        Err(reply) => return Ok(reply),
    };
    let args = vec![Arg::Value(device.0), Arg::Block(vec![0; CAPS_BYTES])];
    Ok(leaf::call(ctx, target, args, &asked))
}

/// GetDeviceCaps が `result` で戻った続き。
///
/// # 契約
/// - 拒む: 渡した中身が戻っていないか、名前の置き場を取れなければ `End`
/// - 後: 失敗の HRESULT と名前の無い版は NULL、他は名前の文字列の番地 @test(sake::guests d3dxprofile::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<D3dx9>, Asked, u32, &[Vec<u8>]) -> Result<Reply, End>)]
pub(super) fn returned(ctx: &mut Ctx<'_, '_, D3dx9>, asked: Asked, result: u32, contents: &[Vec<u8>]) -> Result<Reply, End> {
    if result.cast_signed() < 0 {
        return Ok(Reply::Return(0));
    }
    let caps = contents.last().and_then(|block| <&[u8; CAPS_BYTES]>::try_from(block.as_slice()).ok()).ok_or(state("装置に渡した D3DCAPS9 が戻っていない"))?;
    let mut words = [0; CAPS_WORDS];
    for (to, from) in words.iter_mut().zip(caps.as_chunks::<4>().0) {
        *to = u32::from_le_bytes(*from);
    }
    let kind = match asked {
        Asked::Vertex => Kind::Vertex,
        Asked::Pixel => Kind::Pixel,
        Asked::Texture(_) => return Err(state("テクスチャの続きが名前の続きに来た")),
        Asked::Surface(_) => return Err(state("面から面への読み込みの続きが名前の続きに来た")),
        Asked::Load(_) => return Err(state("画素の読み込みの続きが名前の続きに来た")),
        Asked::File(_) => return Err(state("ファイルのテクスチャの続きが名前の続きに来た")),
        Asked::Constants(_) => return Err(state("定数の続きが名前の続きに来た")),
        Asked::Fill(_) => return Err(state("関数で塗る続きが名前の続きに来た")),
        Asked::Save(_) => return Err(state("画像ファイルにする続きが名前の続きに来た")),
    };
    match rules::profile(&words, kind) {
        Some(name) => Ok(Reply::Return(name_address(ctx, name)?.get())),
        None => Ok(Reply::Return(0)),
    }
}

/// 名前 `name` の文字列の番地。初めて求められたときに全ての名前をプロセスのヒープの一つのブロックに置く。
///
/// # 契約
/// - 拒む: ブロックを取れなければ `Limit`。書けなければ `End`
/// - 後: 0 で終わる名前の番地。同じ名前は同じ番地 @test(sake::guests d3dxprofile::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<D3dx9>, Profile) -> Result<Va, End>)]
fn name_address(ctx: &mut Ctx<'_, '_, D3dx9>, name: Profile) -> Result<Va, End> {
    let base = if ctx.dll().names == 0 {
        let size = sake_num::len32(Profile::ALL.len()).and_then(|count| Stride { base: 0, step: NAME_STRIDE }.checked(count)).ok_or(state("名前の置き場の大きさ"))?;
        let base = ctx.heap_alloc(size)?.ok_or(End::Limit(kome::Resource::BackingBytes))?;
        let mut bytes = Vec::new();
        for known in Profile::ALL {
            bytes.extend_from_slice(known.text().as_bytes());
            bytes.extend_from_slice(&[0, 0]);
        }
        if ctx.write_or_raise(Va::new(base), &bytes)?.is_err() {
            return Err(state("確保したばかりの名前の置き場に書けない"));
        }
        ctx.dll_mut().names = base;
        base
    } else {
        ctx.dll().names
    };
    let number = Profile::ALL.iter().position(|known| *known == name).and_then(sake_num::len32);
    number.and_then(|number| Stride { base, step: NAME_STRIDE }.checked(number)).map(Va::new).ok_or(state("名前の番地"))
}
