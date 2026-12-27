//! ゲストが呼ぶ SetDefaults と Set* の入口。

use sake::end::End;
use sake::guest::Va;
use sake::win::Reply;
use sake::win::args::{ComObject, DataLength, Passed};
use sake::win::ctx::Ctx;
use sake_d3dx9_core::address::Stride;
use sake_d3dx9_core::constants::write::{Kind, Layout, Source, whole_words};

use super::super::super::D3dx9;
use super::super::opened;
use super::{Call, Data, NAME, Target, Words, apply, started};

/// ID3DXConstantTable::SetDefaults。
///
/// # 契約
/// - 拒む: 表でないポインタなら `End`
/// - 後: 既定値のある表の定数を順に、写しの中の既定値をそのまま装置へ渡して書く。無ければ装置に触れずに S_OK @test(sake::guests d3dxset::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<D3dx9>, (ComObject, ComObject)) -> Result<Reply, End>)]
pub(in crate::d3dx9::constants) fn set_defaults(ctx: &mut Ctx<'_, '_, D3dx9>, (this, device): (ComObject, ComObject)) -> Result<Reply, End> {
    let read = match opened(ctx, NAME, this)? {
        Ok(read) => read,
        Err(reply) => return Ok(reply),
    };
    let mut calls = Vec::new();
    for preset in read.table.presets() {
        let address = Stride { base: read.at.buffer, step: 1 }.at(preset.offset);
        calls.push(Call { set: preset.set, start: preset.start, count: preset.count, words: Words::Guest(address) });
    }
    started(ctx, device, read.table.vertex(), &calls)
}

/// SetValue。
///
/// # 契約
/// - 拒む: [`apply`] と同じ
/// - 後: 定数の型のままの `bytes` バイトの値を書く @test(sake::guests d3dxset::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<D3dx9>, (ComObject, ComObject, Va, Va, DataLength)) -> Result<Reply, End>)]
pub(in crate::d3dx9::constants) fn set_value(ctx: &mut Ctx<'_, '_, D3dx9>, (this, device, handle, data, bytes): (ComObject, ComObject, Va, Va, DataLength)) -> Result<Reply, End> {
    let source = Source { kind: None, layout: Layout::Dense, gathered: false };
    apply(ctx, Target { this, device, handle }, source, Data::At(data), whole_words(bytes.0))
}

/// 型 `kind` の値一つを書く。
fn single(ctx: &mut Ctx<'_, '_, D3dx9>, target: Target, kind: Kind, value: Passed) -> Result<Reply, End> {
    apply(ctx, target, Source { kind: Some(kind), layout: Layout::Dense, gathered: false }, Data::Word(value.0), 1)
}

/// 並び `data` の値 `count` 個を書く。
fn many(ctx: &mut Ctx<'_, '_, D3dx9>, target: Target, source: Source, (data, count): (Va, DataLength)) -> Result<Reply, End> {
    let data = if source.gathered { Data::Pointers(data) } else { Data::At(data) };
    apply(ctx, target, source, data, source.words(count.0))
}

macro_rules! singles {
    ($($(#[doc = $doc:literal])+ $name:ident => $kind:ident,)+) => {$(
        $(#[doc = $doc])+
        ///
        /// # 契約
        /// - 拒む: [`apply`] と同じ
        /// - 後: 値一つの並びを書く @test(sake::guests d3dxset::the_default_host_matches_windows)
        #[flux_rs::spec(fn(&mut Ctx<D3dx9>, (ComObject, ComObject, Va, Passed)) -> Result<Reply, End>)]
        pub(in crate::d3dx9::constants) fn $name(ctx: &mut Ctx<'_, '_, D3dx9>, (this, device, handle, value): (ComObject, ComObject, Va, Passed)) -> Result<Reply, End> {
            single(ctx, Target { this, device, handle }, Kind::$kind, value)
        }
    )+};
}

singles! {
    /// SetBool。
    set_bool => Bool,
    /// SetInt。
    set_int => Int,
    /// SetFloat。
    set_float => Float,
}

macro_rules! arrays {
    ($($(#[doc = $doc:literal])+ $name:ident => $kind:ident $layout:ident $gathered:literal,)+) => {$(
        $(#[doc = $doc])+
        ///
        /// # 契約
        /// - 拒む: [`apply`] と同じ
        /// - 後: `count` 個の値を書く @test(sake::guests d3dxset::the_default_host_matches_windows)
        #[flux_rs::spec(fn(&mut Ctx<D3dx9>, (ComObject, ComObject, Va, Va, DataLength)) -> Result<Reply, End>)]
        pub(in crate::d3dx9::constants) fn $name(ctx: &mut Ctx<'_, '_, D3dx9>, (this, device, handle, data, count): (ComObject, ComObject, Va, Va, DataLength)) -> Result<Reply, End> {
            let source = Source { kind: Some(Kind::$kind), layout: Layout::$layout, gathered: $gathered };
            many(ctx, Target { this, device, handle }, source, (data, count))
        }
    )+};
}

arrays! {
    /// SetBoolArray。
    set_bool_array => Bool Dense false,
    /// SetIntArray。
    set_int_array => Int Dense false,
    /// SetFloatArray。
    set_float_array => Float Dense false,
    /// SetVectorArray。
    set_vector_array => Float Lanes false,
    /// SetMatrixArray。
    set_matrix_array => Float Blocks false,
    /// SetMatrixPointerArray。
    set_matrix_pointer_array => Float Blocks true,
    /// SetMatrixTransposeArray。
    set_matrix_transpose_array => Float Transposed false,
    /// SetMatrixTransposePointerArray。
    set_matrix_transpose_pointer_array => Float Transposed true,
}

macro_rules! ones {
    ($($(#[doc = $doc:literal])+ $name:ident => $layout:ident,)+) => {$(
        $(#[doc = $doc])+
        ///
        /// # 契約
        /// - 拒む: [`apply`] と同じ
        /// - 後: ベクトルか行列一つを書く @test(sake::guests d3dxset::the_default_host_matches_windows)
        #[flux_rs::spec(fn(&mut Ctx<D3dx9>, (ComObject, ComObject, Va, Va)) -> Result<Reply, End>)]
        pub(in crate::d3dx9::constants) fn $name(ctx: &mut Ctx<'_, '_, D3dx9>, (this, device, handle, data): (ComObject, ComObject, Va, Va)) -> Result<Reply, End> {
            let source = Source { kind: Some(Kind::Float), layout: Layout::$layout, gathered: false };
            apply(ctx, Target { this, device, handle }, source, Data::At(data), source.words(1))
        }
    )+};
}

ones! {
    /// SetVector。
    set_vector => Lanes,
    /// SetMatrix。
    set_matrix => Blocks,
    /// SetMatrixTranspose。
    set_matrix_transpose => Transposed,
}
