//! 資源の中身を写す命令 (UpdateSubresource・CopySubresourceRegion・CopyResource・ResolveSubresource・GenerateMips)。
//!
//! 実機 (guest/d3d11use.golden): 空か逆さの箱、無い番、仲間でない形、寸法の違う資源への呼び出しは何も変えない。
//! 写し先か写し元の外へ出る箱は装置を外すので、ここでは止める。

use sake_raster::texel::fields;
use sake_winapi::args::{ComObject, DataLength, DxgiFormat, Flags, Index, Number};
use sake_winapi::guest::Va;
use sake_winapi::step::{Halt, Operation};

use super::super::queries::{Told, tell, told};
use super::super::{Binding, Dropped, Rebinding};
use super::{Rows, gather, held, live, read_box, resource, view_as};
use crate::cases::D3d11CoreCase;
use crate::copy::{alike, constants, copies, inside, resolves, twins, updates};
use crate::describe::AUTOGEN;
use crate::formats::support;
use crate::lives::Id;
use crate::mips::steps;
use crate::object::commands::Command;
use crate::object::lookup::missing;
use crate::object::parts::Resource;
use crate::resource::{BIND_CONSTANT, MISC_MIPS, Shape, Usage};
use crate::view::{Dimension, Role};

/// 理由 `case` で止まる。
fn refused(case: D3d11CoreCase) -> Halt {
    Halt::Refused(case.into())
}

/// UpdateSubresource の引数。文脈・資源・番・箱・画素・行の歩幅・面の歩幅。
type Updated = (ComObject, ComObject, Index, Va, Va, DataLength, DataLength);

/// 資源の番の箱の画素を、ゲストのメモリから旗 `flags` で書き換える命令を出す。
fn update(mut binding: Binding<'_>, (this, target, sub, corners, data, row, slice): Updated, flags: u32) -> Told {
    let Some(context) = live(binding.objects, this.0)? else { return told() };
    let (to, found) = resource(binding.objects, target.0)?;
    if found.usage != Usage::Default || found.samples != 1 {
        return Err(refused(D3d11CoreCase::UpdateTarget));
    }
    let boxed = found.bind & BIND_CONSTANT != 0 && corners.get() != 0;
    let unit = found.unit;
    let Some(part) = found.part(sub.0).filter(|_| updates(flags)) else { return told() };
    let Some(region) = read_box(&mut binding.guest, corners, part.level.size)? else { return told() };
    if !inside(region, part.level.size, unit.block) {
        return Err(refused(D3d11CoreCase::OutsideResource));
    }
    if boxed && !constants(region, flags) {
        return told();
    }
    let bytes = gather(&mut binding.guest, unit, region.1, Rows { at: data, row, slice })?;
    tell(context, vec![Command::Write { to, sub: sub.0, region: region.into(), bytes }])
}

/// 番号の付いた資源。
type Numbered<'a> = (Id, &'a Resource);

/// 写す命令の、写し先と写し元。
fn ends<'a>(binding: &'a Binding<'_>, to: ComObject, from: ComObject) -> Result<[Numbered<'a>; 2], Halt> {
    let (target, source) = (resource(binding.objects, to.0)?, resource(binding.objects, from.0)?);
    if target.1.usage == Usage::Immutable { Err(refused(D3d11CoreCase::CopyTarget)) } else { Ok([target, source]) }
}

/// CopySubresourceRegion の引数。文脈・写し先・番・左・上・奥・写し元・番・箱。
type Copied = (ComObject, ComObject, Index, Number, Number, Number, ComObject, Index, Va);

/// 写し元の箱の画素を、旗 `flags` で写し先へ写す命令を出す。
fn copy(mut binding: Binding<'_>, (this, to, to_sub, x, y, z, from, from_sub, corners): Copied, flags: u32) -> Told {
    let Some(context) = live(binding.objects, this.0)? else { return told() };
    let [(to, target), (from, source)] = ends(&binding, to, from)?;
    if target.samples != 1 || source.samples != 1 {
        return Err(refused(D3d11CoreCase::CopyTarget));
    }
    let block = target.unit.block;
    let parts = target.part(to_sub.0).zip(source.part(from_sub.0)).filter(|_| alike(target, source) && copies(flags));
    let Some((into, part)) = parts else { return told() };
    let Some(region) = read_box(&mut binding.guest, corners, part.level.size)? else { return told() };
    let place = ([x.0, y.0, z.0], region.1);
    if !inside(region, part.level.size, block) || !inside(place, into.level.size, block) {
        return Err(refused(D3d11CoreCase::OutsideResource));
    }
    tell(context, vec![Command::Copy { to, to_sub: to_sub.0, place: place.into(), from, from_sub: from_sub.0, region: region.into() }])
}

/// 同じ形の別の資源なら、全ての番を写す命令を出す。
fn replicate(binding: &Binding<'_>, (this, to, from): (ComObject, ComObject, ComObject)) -> Told {
    let Some(context) = live(binding.objects, this.0)? else { return told() };
    let [(to, target), (from, source)] = ends(binding, to, from)?;
    if !twins(target, source) || to == from {
        return told();
    }
    let mut commands = Vec::new();
    for sub in 0..target.subs() {
        let part = source.part(sub).ok_or_else(|| missing("資源の番が無い"))?;
        let whole = ([0; 3], part.level.size);
        commands.push(Command::Copy { to, to_sub: sub, place: whole.into(), from, from_sub: sub, region: whole.into() });
    }
    tell(context, commands)
}

/// ResolveSubresource の引数。文脈・写し先・番・写し元・番・形。
type Resolved = (ComObject, ComObject, Index, ComObject, Index, DxgiFormat);

/// 標本の多い面をまとめる命令を出す。1D と 3D の資源は標本が一つで、写し元の番の全体を写し先の番の始めへ写す (guest/d3d11ignored.golden)。
fn resolve(binding: &Binding<'_>, (this, to, to_sub, from, from_sub, format): Resolved) -> Told {
    let Some(context) = live(binding.objects, this.0)? else { return told() };
    let ((to, target), (from, source)) = (resource(binding.objects, to.0)?, resource(binding.objects, from.0)?);
    let parts = target.part(to_sub.0).zip(source.part(from_sub.0)).filter(|_| to != from && target.shape == source.shape && resolves(target, source, format.0));
    let Some((into, part)) = parts else { return told() };
    let command = match target.shape {
        Shape::Buffer => return told(),
        Shape::Plane => Command::Resolve { to, to_sub: to_sub.0, from, from_sub: from_sub.0, format: format.0 },
        Shape::Line | Shape::Volume => {
            let whole = ([0; 3], part.level.size);
            // 写し元が写し先の番より大きいと、実機は装置を失う。
            if !inside(whole, into.level.size, target.unit.block) {
                return Err(refused(D3d11CoreCase::OutsideResource));
            }
            Command::Copy { to, to_sub: to_sub.0, place: whole.into(), from, from_sub: from_sub.0, region: whole.into() }
        }
    };
    tell(context, vec![command])
}

/// 見え方の見る段の下を作る命令を出す。
fn shrink(binding: &Binding<'_>, (this, view): (ComObject, ComObject)) -> Told {
    let Some(context) = live(binding.objects, this.0)? else { return told() };
    if view.0 == 0 {
        return told();
    }
    let (_, found) = view_as(binding.objects, view.0, Role::Shader)?;
    let (id, format, volume) = (found.resource, found.format, found.dimension == Dimension::Volume);
    let made = held(binding.objects, id)?;
    // 旗の無い資源は何も作らない (guest/d3d11ignored.golden)。
    if made.misc & MISC_MIPS == 0 {
        return told();
    }
    if support(format) & AUTOGEN == 0 || fields(format).is_none() {
        return Err(refused(D3d11CoreCase::MipFormat));
    }
    let steps = steps(made.mips, &found.range).ok_or_else(|| refused(D3d11CoreCase::MipRange))?;
    tell(context, vec![Command::Mips { resource: id, format, volume, steps: steps.into_iter().collect() }])
}

issuing! {
    /// ID3D11DeviceContext::UpdateSubresource。
    ///
    /// # 契約
    /// - 拒む: 文脈と資源でない、DEFAULT でないか標本が二つ以上の資源、資源の外へ出る箱、読めない番地
    /// - 後: 箱の画素を写す命令を出す。空か逆さの箱と無い番は何も変えない @test(sake_d3d11_core::object::binding::tests::issuing::an_update_carries_the_guest_bytes) @test(sake::guests d3d11use::the_default_host_matches_windows)
    UpdateSubresource(Updated) = |binding: Binding<'_>, args| update(binding, args, 0);
    /// ID3D11DeviceContext1::UpdateSubresource1。
    ///
    /// # 契約
    /// - 拒む: UpdateSubresource と同じ
    /// - 後: 旗の付いた UpdateSubresource。受けない旗と、定数のバッファの当たらない箱は何も変えない @test(sake_d3d11_core::object::binding::tests::issuing::an_update_carries_the_guest_bytes) @test(sake::guests d3d11copies::the_default_host_matches_windows)
    UpdateSubresource1((ComObject, ComObject, Index, Va, Va, DataLength, DataLength, Flags)) = |binding: Binding<'_>, (this, target, sub, corners, data, row, slice, flags): (ComObject, ComObject, Index, Va, Va, DataLength, DataLength, Flags)| {
        update(binding, (this, target, sub, corners, data, row, slice), flags.0)
    };
    /// ID3D11DeviceContext::CopySubresourceRegion。
    ///
    /// # 契約
    /// - 拒む: 文脈と資源でない、IMMUTABLE の写し先、標本が二つ以上の資源、写し元か写し先の外へ出る箱、読めない番地
    /// - 後: 写し元の箱の画素を写す命令を出す。空か逆さの箱、無い番、仲間でない形は何も変えない @test(sake_d3d11_core::object::binding::tests::issuing::a_copy_covers_the_source) @test(sake::guests d3d11use::the_default_host_matches_windows)
    CopySubresourceRegion(Copied) = |binding: Binding<'_>, args| copy(binding, args, 0);
    /// ID3D11DeviceContext1::CopySubresourceRegion1。
    ///
    /// # 契約
    /// - 拒む: CopySubresourceRegion と同じ
    /// - 後: 旗の付いた CopySubresourceRegion。受けない旗は何も変えない @test(sake_d3d11_core::object::binding::tests::issuing::a_copy_covers_the_source) @test(sake::guests d3d11copies::the_default_host_matches_windows)
    CopySubresourceRegion1((ComObject, ComObject, Index, Number, Number, Number, ComObject, Index, Va, Flags)) = |binding: Binding<'_>, (this, to, to_sub, x, y, z, from, from_sub, corners, flags): (ComObject, ComObject, Index, Number, Number, Number, ComObject, Index, Va, Flags)| {
        copy(binding, (this, to, to_sub, x, y, z, from, from_sub, corners), flags.0)
    };
    /// ID3D11DeviceContext::CopyResource。
    ///
    /// # 契約
    /// - 拒む: 文脈と資源でないか、IMMUTABLE の写し先
    /// - 後: 次元・仲間・寸法・段・枚・標本の数が同じ、別の資源なら全ての番を写す。他は何も変えない @test(sake_d3d11_core::object::binding::tests::issuing::a_copy_covers_the_source) @test(sake::guests d3d11use::the_default_host_matches_windows)
    CopyResource((ComObject, ComObject, ComObject)) = |binding: Binding<'_>, args| replicate(&binding, args);
    /// ID3D11DeviceContext::ResolveSubresource。
    ///
    /// # 契約
    /// - 拒む: 文脈と資源でない、写し元が写し先の番より大きい 1D か 3D の組
    /// - 後: まとめられる組なら命令を出す (1D と 3D は写し)。まとめられない形・使い方・次元の違う組・バッファ・標本の多い写し先・同じ資源と、無い番は何も変えない @test(sake_d3d11_core::object::binding::tests::issuing::a_resource_is_not_resolved_into_a_buffer) @test(sake::guests d3d11resolve::the_default_host_matches_windows) @test(sake::guests d3d11ignored::the_default_host_matches_windows)
    ResolveSubresource(Resolved) = |binding: Binding<'_>, args| resolve(&binding, args);
    /// ID3D11DeviceContext::GenerateMips。
    ///
    /// # 契約
    /// - 拒む: 文脈とシェーダの見え方でない、作れない形、次の枚に届く見え方
    /// - 後: 見える段を順に作る命令を出す。NULL の見え方と旗の無い資源は何もしない @test(sake_d3d11_core::object::binding::tests::issuing::a_null_view_makes_no_levels) @test(sake::guests d3d11ignored::the_default_host_matches_windows) @test(sake::guests d3d11mips::the_default_host_matches_windows)
    GenerateMips((ComObject, ComObject)) = |binding: Binding<'_>, args| shrink(&binding, args);
}
