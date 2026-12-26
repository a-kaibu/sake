//! D3DX 9 (d3dx9_35.dll): シェーダーの文を組み立てる `D3DXAssembleShader` 。
//!
//! 組み立ての規則 ([`asm`]) は文のバイト列から語と知らせへの純粋な関数で、返す値と知らせの文は Windows 実機の出力
//! (guest/asmps10.golden) で確かめる。

use sake::win::ole32::com::Counted;
use sake_save::Save;
use crate::d3dcompiler::D3dcompiler;
mod api;
mod shader;
use sake_shader::assemble as asm;
pub mod cases;
mod math;
mod needs;
mod profile;
mod texture;


/// d3dx9_35.dll の状態。
#[derive(Debug, Default, Save)]
pub struct D3dx9 {
    /// 組み立てを呼んだことがあるか (初めての呼び出しだけが最後のエラーを 0 にする)。
    #[save(1)]
    assembled: bool,
    /// 作った ID3DXMatrixStack。
    #[save(2, absent = Counted::default())]
    stacks: Counted<math::api::stack::Stack>,
    /// シェーダーのプロファイルの名前を置いたブロック (0 はまだ置いていない)。
    #[save(3, absent = 0)]
    names: u32,
}

sake::win::leaf::leaf!(D3dx9, D3dx9, continues profile::Asked, beside D3dcompiler, interfaces &math::api::stack::INTERFACES);

/// この DLL の関数の表。win/d3dx9/ の下の `static APIS` を全て並べる。
static TABLES: &[&[sake::win::api::Api]] = &[
    &api::APIS,
    &shader::APIS,
    &profile::APIS,
    &texture::APIS,
    &math::api::APIS,
    &math::api::stack::APIS,
];

impl sake::win::leaf::Continues for D3dx9 {
    fn returned(ctx: &mut sake::win::ctx::Ctx<'_, '_, D3dx9>, next: profile::Asked, result: u32, contents: &[Vec<u8>]) -> Result<sake::win::Reply, sake::end::End> {
        match next {
            profile::Asked::Texture(job) => texture::returned(ctx, job, result, contents),
            profile::Asked::Vertex | profile::Asked::Pixel => profile::returned(ctx, next, result, contents),
        }
    }
}

impl sake::win::ctx::SetsLastError for D3dx9 {}

impl From<sake_shader::assemble::Refusal> for cases::D3dx9Case {
    fn from(refusal: sake_shader::assemble::Refusal) -> Self {
        match refusal {
            sake_shader::assemble::Refusal::UnmeasuredErrors => cases::D3dx9Case::UnmeasuredErrors,
            sake_shader::assemble::Refusal::UnmeasuredSource => cases::D3dx9Case::UnmeasuredSource,
        }
    }
}
