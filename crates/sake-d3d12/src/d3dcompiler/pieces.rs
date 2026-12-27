//! 反映の中の、定数バッファ・変数・型のオブジェクト (ID3D11ShaderReflectionConstantBuffer・Variable・Type)。
//!
//! 参照を数えず、反映と共に消える。無いものを頼まれると、プロセスに一組だけの「無い」オブジェクトを返し、その方法は E_FAIL か
//! 自分たちを返す。

use sake_num::{Absent, OrAbsent as _};
use sake_save::Save;
use sake::end::End;
use sake::guest::{Va, host_len};
use sake::win::Reply;
use sake::win::api::unsupported;
use sake::win::args::{ComObject, Index};
use crate::d3dcompiler::cases::D3dcompilerCase;
use sake::win::ctx::Ctx;
use sake::win::ole32::com::S_OK;
use sake::win::state;

use super::api::E_FAIL;
use super::reflect::{Held, S_FALSE, describe, named, read_label};
use super::reflection::address;
use super::resources::{Buffer, Resources, Type, Variable, interface_slot};
use super::{D3dcompiler, vtables};
mod types;
pub(super) use types::{type_get_desc, type_get_member_type_by_index, type_get_member_type_by_name, type_get_member_type_name, type_is_equal, type_get_sub_type, type_get_base_class, type_get_num_interfaces, type_get_interface_by_index, type_is_of_type, type_implements_interface};
mod buffers;
pub(super) use buffers::{buffer_get_desc, buffer_get_variable_by_index, buffer_get_variable_by_name, variable_get_desc, variable_get_type, variable_get_buffer, variable_get_interface_slot};

/// 反映 `owner` の中の `index` 番目のもの。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub(super) struct Part {
    /// 反映の番地。
    #[save(1)]
    owner: u32,
    /// 番号。
    #[save(2)]
    index: usize,
}

/// オブジェクトが指すもの。無いもののオブジェクトは `None`。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub(super) enum Piece {
    /// 定数バッファ。
    #[save(1)]
    Buffer(#[save(1)] Option<Part>),
    /// 変数。
    #[save(2)]
    Variable(#[save(1)] Option<Part>),
    /// 型。
    #[save(3)]
    Type(#[save(1)] Option<Part>),
}

/// 無いもののオブジェクト。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub(super) struct Nothing {
    /// 無い定数バッファ。
    #[save(1)]
    pub(super) buffer: u32,
    /// 無い変数。
    #[save(2)]
    pub(super) variable: u32,
    /// 無い型。
    #[save(3)]
    pub(super) kind: u32,
    /// 無い型の持つ変数の名前。
    #[save(4)]
    label: u32,
}

/// 一つの反映の作ったオブジェクトの番地 (番号の順)。
#[derive(Debug, Default, Save)]
pub(super) struct Owned {
    /// 定数バッファ。
    #[save(1)]
    buffers: Vec<u32>,
    /// 変数。
    #[save(2)]
    variables: Vec<u32>,
    /// 型。
    #[save(3)]
    types: Vec<u32>,
}

/// 指すものが `piece` のオブジェクトを作る。
///
/// # 契約
/// - 拒む: 区画を作れなければ `End`
/// - 後: 新しい区画の番地で、`piece` を指すと覚えた @test(sake::guests d3dreflect::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<D3dcompiler>, Piece) -> Result<u32, End>)]
fn create(ctx: &mut Ctx<'_, '_, D3dcompiler>, piece: Piece) -> Result<u32, End> {
    let addr = ctx.com_object(match piece {
        Piece::Buffer(_) => &vtables::ID3D11SHADERREFLECTIONCONSTANTBUFFER,
        Piece::Variable(_) => &vtables::ID3D11SHADERREFLECTIONVARIABLE,
        Piece::Type(_) => &vtables::ID3D11SHADERREFLECTIONTYPE,
    })?;
    ctx.dll_mut().reflections.pieces.insert(addr, piece);
    Ok(addr)
}

impl Nothing {
    /// 無いもののオブジェクトの組。初めてなら作る。
    ///
    /// # 契約
    /// - 拒む: 区画かヒープのブロックを取れなければ `End`
    /// - 後: プロセスに一組だけのオブジェクト @test(sake::guests d3dreflectkin::the_default_host_matches_windows)
    #[flux_rs::spec(fn(&mut Ctx<D3dcompiler>) -> Result<Self, End>)]
    fn get(ctx: &mut Ctx<'_, '_, D3dcompiler>) -> Result<Self, End> {
        const LABEL: &[u8; 9] = b"$Invalid\0";
        if let Some(nothing) = ctx.dll().reflections.nothing {
            return Ok(nothing);
        }
        let label = ctx.heap_alloc(9)?.ok_or(End::Limit(kome::Resource::BackingBytes))?;
        if ctx.write_or_raise(Va::new(label), LABEL)?.is_err() {
            return Err(state("取ったばかりのブロックに書けない"));
        }
        let nothing = Self { buffer: create(ctx, Piece::Buffer(None))?, variable: create(ctx, Piece::Variable(None))?, kind: create(ctx, Piece::Type(None))?, label };
        ctx.dll_mut().reflections.nothing = Some(nothing);
        Ok(nothing)
    }

    /// 見つけたオブジェクト `found` か、無ければ無いもののオブジェクトのうち `pick` の選ぶものを返す。
    ///
    /// # 契約
    /// - 拒む: 無いもののオブジェクトを作れなければ `End`
    /// - 後: オブジェクトの番地の答え @test(sake::guests d3dreflectkin::the_default_host_matches_windows)
    #[flux_rs::spec(fn(&mut Ctx<D3dcompiler>, Option<u32>, _) -> Result<Reply, End>)]
    pub(super) fn or(ctx: &mut Ctx<'_, '_, D3dcompiler>, found: Option<u32>, pick: impl Fn(Self) -> u32) -> Result<Reply, End> {
        Ok(Reply::Return(match found {
            Some(addr) => addr,
            None => pick(Self::get(ctx)?),
        }))
    }
}

impl Owned {
    /// 反映 `owner` の `resources` の全てのオブジェクトを作る。
    ///
    /// # 契約
    /// - 拒む: 区画を作れなければ `End`
    /// - 後: 定数バッファ・変数・型ごとに一つのオブジェクト @test(sake::guests d3dreflect::the_default_host_matches_windows)
    #[flux_rs::spec(fn(&mut Ctx<D3dcompiler>, u32, Option<&Resources>) -> Result<Self, End>)]
    pub(super) fn create(ctx: &mut Ctx<'_, '_, D3dcompiler>, owner: u32, resources: Option<&Resources>) -> Result<Self, End> {
        let mut owned = Self::default();
        let Some(resources) = resources else { return Ok(owned) };
        for index in 0..resources.buffers.len() {
            owned.buffers.push(create(ctx, Piece::Buffer(Some(Part { owner, index })))?);
        }
        for index in 0..resources.variables.len() {
            owned.variables.push(create(ctx, Piece::Variable(Some(Part { owner, index })))?);
        }
        for index in 0..resources.types.len() {
            owned.types.push(create(ctx, Piece::Type(Some(Part { owner, index })))?);
        }
        Ok(owned)
    }

    /// 全てのオブジェクトを消す。
    ///
    /// # 契約
    /// - 拒む: 区画を空けられなければ `End`
    /// - 後: 番地はどれもオブジェクトでなくなる @test(sake::guests d3dreflect::the_default_host_matches_windows)
    #[flux_rs::spec(fn(Self, &mut Ctx<D3dcompiler>) -> Result<(), End>)]
    pub(super) fn destroy(self, ctx: &mut Ctx<'_, '_, D3dcompiler>) -> Result<(), End> {
        for list in [self.buffers, self.variables, self.types] {
            for addr in list {
                ctx.dll_mut().reflections.pieces.remove(&addr);
                ctx.free_com_object(addr)?;
            }
        }
        Ok(())
    }

    /// `index` 番目の定数バッファの番地。
    pub(super) fn buffer(&self, index: usize) -> Option<u32> {
        self.buffers.get(index).copied()
    }

    /// `index` 番目の変数の番地。
    pub(super) fn variable(&self, index: usize) -> Option<u32> {
        self.variables.get(index).copied()
    }
}

/// `this` の指すもの。
///
/// # 契約
/// - 拒む: 反映の中のオブジェクトでないポインタなら `End`
/// - 後: 覚えているもの @test(sake::guests d3dreflect::the_default_host_matches_windows)
fn piece(ctx: &Ctx<'_, '_, D3dcompiler>, api: &'static str, this: u32) -> Result<Piece, End> {
    ctx.dll().reflections.pieces.get(&this).copied().ok_or(unsupported(api, D3dcompilerCase::NotReflection))
}

/// 反映の中の `part` を、反映と共に取る。
fn part<'c, T>(ctx: &'c Ctx<'_, '_, D3dcompiler>, part: Part, pick: impl Fn(&'c Resources) -> &'c Vec<T>) -> Result<(&'c Held, &'c Resources, &'c T), End> {
    let held = ctx.dll().reflections.held(part.owner).ok_or(state("オブジェクトの元の反映"))?;
    let resources = held.read.resources.as_ref().ok_or(state("オブジェクトの元の反映の情報"))?;
    let found = pick(resources).get(part.index).ok_or(state("オブジェクトの指すもの"))?;
    Ok((held, resources, found))
}

/// `this` の定数バッファ。無い定数バッファなら `None`。
///
/// # 契約
/// - 拒む: 定数バッファのオブジェクトでないポインタなら `End`
/// - 後: 反映と、その中の定数バッファ @test(sake::guests d3dreflect::the_default_host_matches_windows)
fn buffer<'c>(ctx: &'c Ctx<'_, '_, D3dcompiler>, api: &'static str, this: u32) -> Result<Option<(&'c Held, &'c Resources, &'c Buffer)>, End> {
    match piece(ctx, api, this)? {
        Piece::Buffer(Some(found)) => part(ctx, found, |resources| &resources.buffers).map(Some),
        Piece::Buffer(None) => Ok(None),
        Piece::Variable(_) | Piece::Type(_) => Err(unsupported(api, D3dcompilerCase::NotReflection)),
    }
}

/// `this` の変数。無い変数なら `None`。
///
/// # 契約
/// - 拒む: 変数のオブジェクトでないポインタなら `End`
/// - 後: 反映と、その中の変数 @test(sake::guests d3dreflect::the_default_host_matches_windows)
fn variable<'c>(ctx: &'c Ctx<'_, '_, D3dcompiler>, api: &'static str, this: u32) -> Result<Option<(&'c Held, &'c Resources, &'c Variable)>, End> {
    match piece(ctx, api, this)? {
        Piece::Variable(Some(found)) => part(ctx, found, |resources| &resources.variables).map(Some),
        Piece::Variable(None) => Ok(None),
        Piece::Buffer(_) | Piece::Type(_) => Err(unsupported(api, D3dcompilerCase::NotReflection)),
    }
}

/// `this` の型。無い型なら `None`。
///
/// # 契約
/// - 拒む: 型のオブジェクトでないポインタなら `End`
/// - 後: 反映と、その中の型 @test(sake::guests d3dreflect::the_default_host_matches_windows)
fn kind<'c>(ctx: &'c Ctx<'_, '_, D3dcompiler>, api: &'static str, this: u32) -> Result<Option<(&'c Held, &'c Resources, &'c Type)>, End> {
    match piece(ctx, api, this)? {
        Piece::Type(Some(found)) => part(ctx, found, |resources| &resources.types).map(Some),
        Piece::Type(None) => Ok(None),
        Piece::Buffer(_) | Piece::Variable(_) => Err(unsupported(api, D3dcompilerCase::NotReflection)),
    }
}

/// 語 `words` を `out` へ書いて S_OK を返す。無いもの (`None`) と NULL の出力先は E_FAIL。
///
/// # 契約
/// - 拒む: 止める失敗なら `End`
/// - 後: 書けば S_OK、断れば何も書かず E_FAIL、書けなければ access violation の答え @test(sake::guests d3dreflectkin::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<D3dcompiler>, Va, Option<Vec<u32>>) -> Result<Reply, End>)]
fn describe_piece(ctx: &mut Ctx<'_, '_, D3dcompiler>, out: Va, words: Option<Vec<u32>>) -> Result<Reply, End> {
    match words {
        Some(words) if out.get() != 0 => describe(ctx, out, &words),
        _ => Ok(Reply::Return(E_FAIL)),
    }
}
