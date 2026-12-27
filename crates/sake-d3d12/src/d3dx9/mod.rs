//! D3DX 9 (d3dx9_35.dll): シェーダーの文を組み立てる `D3DXAssembleShader` 。
//!
//! 組み立ての規則 ([`asm`]) は文のバイト列から語と知らせへの純粋な関数で、返す値と知らせの文は Windows 実機の出力
//! (guest/asmps10.golden) で確かめる。

use sake_ordered::BTreeMap;

use kome::IoId;
use sake::guest::Va;
use sake::win::ole32::com::Counted;
use sake::win::leaf::{Reads, enter};
use sake_save::Save;
use sake_d3dx9_core::font::Fonts;
use sake_d3dx9_core::sprite::Sprites;
use sake_user32::desk::Desk;
use crate::d3dcompiler::D3dcompiler;
mod api;
mod shader;
mod image;
mod constants;
mod from_surface;
mod load;
mod file;
mod fill;
mod font;
mod save;
mod sprite;
use sake_shader::assemble as asm;
pub mod cases;
mod math;
mod needs;
mod resource;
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
    /// 画像のファイルの読み込みと、答えを書く先。
    #[save(4, absent = BTreeMap::new())]
    image_reads: BTreeMap<IoId, Va>,
    /// テクスチャにする画像のファイルの読み込み。
    #[save(5, absent = BTreeMap::new())]
    texture_reads: BTreeMap<IoId, file::Reading>,
    /// 面に読み込む画像のファイルの読み込み。
    #[save(6, absent = BTreeMap::new())]
    surface_reads: BTreeMap<IoId, load::Reading>,
    /// 作った ID3DXConstantTable。
    #[save(7, absent = Counted::default())]
    constant_tables: Counted<constants::ConstantTable>,
    /// 作った ID3DXSprite。
    #[save(8, absent = Sprites::default())]
    sprites: Sprites,
    /// 作った ID3DXFont。
    #[save(9, absent = Fonts::default())]
    fonts: Fonts,
}

/// d3dx9 のインターフェイスの全て。
static INTERFACES: [&sake::win::ole32::com::Interface; 4] = [&math::api::stack::ID3DXMATRIXSTACK, &constants::ID3DXCONSTANTTABLE, &sprite::ID3DXSPRITE, &font::ID3DXFONT];

/// 画像のファイルを読み終えた後。
const READS: Reads = Reads {
    settled: |loans, process, at, read| {
        let mut ctx: sake::win::ctx::Ctx<'_, '_, D3dx9> = enter(loans, process, at)?;
        if ctx.dll().texture_reads.contains_key(&read.io) {
            file::settled(&mut ctx, read)
        } else if ctx.dll().surface_reads.contains_key(&read.io) {
            load::settled(&mut ctx, read)
        } else {
            image::settled(&mut ctx, read)
        }
    },
    resumed: Some(|loans, process, at, io| {
        let mut ctx: sake::win::ctx::Ctx<'_, '_, D3dx9> = enter(loans, process, at)?;
        match file::resumed(&mut ctx, io)? {
            Some(reply) => Ok(Some(reply)),
            None => load::resumed(&mut ctx, io),
        }
    }),
    forget: |loans, win, io| {
        if let Some((d3dx9, _, _)) = <D3dx9 as sake::win::ctx::DllState>::lend(loans, win.process()) {
            d3dx9.image_reads.remove(&io);
            d3dx9.texture_reads.remove(&io);
            d3dx9.surface_reads.remove(&io);
        }
        Ok(())
    },
};

sake::win::leaf::leaf!(D3dx9, D3dx9, continues profile::Asked, over Desk, beside D3dcompiler, reads READS, interfaces &INTERFACES);

/// この DLL の関数の表。win/d3dx9/ の下の `static APIS` を全て並べる。
static TABLES: &[&[sake::win::api::Api]] = &[
    &api::APIS,
    &shader::APIS,
    &profile::APIS,
    &texture::APIS,
    &math::api::APIS,
    &math::api::stack::APIS,
    &image::APIS,
    &load::APIS,
    &constants::APIS,
    &from_surface::APIS,
    &file::APIS,
    &fill::APIS,
    &save::APIS,
    &sprite::APIS,
    &font::APIS,
];

impl sake::win::leaf::Continues for D3dx9 {
    fn returned(ctx: &mut sake::win::ctx::Ctx<'_, '_, D3dx9>, next: profile::Asked, result: u32, contents: &[Vec<u8>]) -> Result<sake::win::Reply, sake::end::End> {
        let held = match &next {
            profile::Asked::Texture(job) => job.held(),
            profile::Asked::File(job) => job.held(),
            profile::Asked::Load(job) => job.held(),
            profile::Asked::Fill(job) => job.held(),
            profile::Asked::Constants(job) => job.held(),
            profile::Asked::Vertex | profile::Asked::Pixel | profile::Asked::Save(_) | profile::Asked::Surface(_) => None,
        };
        let reply = match next {
            profile::Asked::Texture(job) => texture::returned(ctx, job, result, contents),
            profile::Asked::Load(job) => load::returned(ctx, job, result, contents),
            profile::Asked::Surface(step) => from_surface::returned(ctx, step, result, contents),
            profile::Asked::Fill(job) => fill::returned(ctx, job, result, contents),
            profile::Asked::Constants(job) => constants::set::returned(ctx, job, result),
            profile::Asked::Save(job) => save::returned(ctx, job, result, contents),
            profile::Asked::File(job) => file::returned(ctx, job, result, contents),
            profile::Asked::Vertex | profile::Asked::Pixel => profile::returned(ctx, next, result, contents),
        }?;
        file::released(ctx, held, reply)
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
