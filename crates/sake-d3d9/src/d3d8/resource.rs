//! 資源の方法 ([`sake_d3d9_core::d3d8::resource`]) に貸す状態と、インターフェイスの番号。

use sake::end::End;
use sake::win::Reply;
use sake::win::ctx::Ctx;
use sake::win::step::Guest;
use sake_d3d9_core::common::Guid;
use sake_d3d9_core::d3d8::resource::Resourcing;

use super::image::put_words;
use super::object::{Face, Kind, retain};
use super::texture::Layout;
use super::{D3D_OK, D3d8};

/// IDirect3DResource8 の番号。
const IID_RESOURCE: Guid = [0x1B36_BB7B, 0x410A_09B7, 0x147D_45B4, 0x3FB3_D730];
/// IDirect3DBaseTexture8 の番号。
const IID_BASE_TEXTURE: Guid = [0xB421_1CFA, 0x4A9F_51B9, 0x99DB_78AB, 0x8E67_BBB2];

impl Face {
    /// この種類が QueryInterface で渡すインターフェイスの、IUnknown の他の番号。
    ///
    /// # 契約
    /// - 後: 自分のインターフェイスと、親のインターフェイス @test(sake::guests d3d8caps::the_default_host_matches_windows) @test(sake::guests d3d8init::the_default_host_matches_windows) @test(sake::guests d3d8lock::the_default_host_matches_windows) @kani(d3d8_kind_identities)
    pub(super) const fn identities(self) -> &'static [Guid] {
        match self {
            Face::Factory => &[[0x1DD9_E8DA, 0x4D40_1C77, 0xFE98_CFB0, 0x1295_FFFD]],
            Face::Device => &[[0x7385_E5DF, 0x41D5_8FE8, 0xB4D7_B686, 0xCFB6_4785]],
            Face::Chain => &[[0x928C_088B, 0x4C6B_76B9, 0x90A5_36A5, 0xCD76_3885]],
            Face::Surface => &[[0xB96E_EBCA, 0x4EA5_B326, 0xF52F_2F88, 0xDD21_E0BA]],
            Face::Volume => &[[0xBD73_49F5, 0x42E4_14F1, 0x2397_799C, 0xC040_DB80]],
            Face::Vertices => &[[0x8AEE_EAC7, 0x44D4_05F9, 0x0B00_91B5, 0x95CB_F10D], IID_RESOURCE],
            Face::Indices => &[[0x0E68_9C9A, 0x44A0_053D, 0x0EDB_929D, 0x860F_753D], IID_RESOURCE],
            Face::Texture(layout) => match layout {
                Layout::Flat => &[[0xE4CD_D575, 0x4F01_2866, 0xEC7E_2EB1, 0x5893_ECE1], IID_BASE_TEXTURE, IID_RESOURCE],
                Layout::Cube => &[[0x3EE5_B968, 0x4C34_2ACA, 0x0C7E_B58B, 0x50B7_193D], IID_BASE_TEXTURE, IID_RESOURCE],
                Layout::Volume => &[[0x4B8A_AAFA, 0x42BA_140F, 0x7E59_3191, 0xAD2E_AAAF], IID_BASE_TEXTURE, IID_RESOURCE],
            },
        }
    }
}

/// オブジェクト `object` の参照を増やして、番地を `out` へ書く。
///
/// # 契約
/// - 拒む: オブジェクトでないか、書けなければ `api` の `End`
/// - 後: 参照が一つ増え、番地を書いて D3D_OK @test(sake::guests d3d8init::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 参照を増やした後で書けずに止まる
#[flux_rs::spec(fn(&mut Ctx<D3d8>, &str, u32, u32) -> Result<Reply, End>)]
pub(super) fn give(ctx: &mut Ctx<'_, '_, D3d8>, api: &'static str, object: u32, out: u32) -> Result<Reply, End> {
    retain(ctx.dll_mut(), api, object)?;
    put_words(ctx, api, out, &[object])?;
    Ok(Reply::Return(D3D_OK))
}

/// 資源の方法 ([`sake_d3d9_core::d3d8::resource`]) の借りる状態。
pub(super) fn resourcing<'a>(ctx: &'a mut Ctx<'_, '_, D3d8>) -> Resourcing<'a, Kind> {
    let process = ctx.process();
    let (d3d, _, _, env) = ctx.layers();
    Resourcing { objects: &mut d3d.objects, guest: Guest::new(env, process) }
}
