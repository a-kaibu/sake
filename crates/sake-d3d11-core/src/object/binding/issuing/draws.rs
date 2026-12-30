//! 描画と計算の命令と、隠れた数えの写し。文脈の状態は命令を出した時の写しを持たせる。

use sake_winapi::args::{ComObject, DataLength, Index, Number, Offset};
use sake_winapi::step::{Halt, Operation};

use super::super::queries::{Told, tell, told};
use super::super::{Binding, Dropped, Rebinding};
use super::{live, resource, view_as};
use crate::vertices::Instances;
use crate::lives::Id;
use crate::object::commands::{Command, Order};
use crate::object::lookup;
use crate::pipeline::Pipeline;
use crate::view::Role;

/// 文脈 `context` の今の状態の写し。
fn snapshot(binding: &Binding<'_>, context: Id) -> Result<Box<Pipeline<Id>>, Halt> {
    Ok(Box::new(lookup::pipeline(binding.objects, context)?.clone()))
}

/// 文脈 `this` に三角形の描画を出す。
fn drawn(binding: &Binding<'_>, this: ComObject, (count, order, instances): (u32, Order, Instances)) -> Told {
    let Some(context) = live(binding.objects, this.0)? else { return told() };
    tell(context, vec![Command::Draw { pipeline: snapshot(binding, context)?, count, order, instances }])
}

/// 引数をバッファから読む命令の、文脈と引数のバッファ。命令を捨てる文脈なら `None`。
fn argued(binding: &Binding<'_>, this: ComObject, buffer: ComObject) -> Result<Option<(Id, Id)>, Halt> {
    let context = lookup::context(binding.objects, this.0)?;
    let (arguments, _) = resource(binding.objects, buffer.0)?;
    Ok(if lookup::detached(binding.objects, context)? { None } else { Some((context, arguments)) })
}

/// 間接の描画を出す。
fn indirect(binding: &Binding<'_>, (this, buffer, offset): (ComObject, ComObject, Index), listed: bool) -> Told {
    let Some((context, arguments)) = argued(binding, this, buffer)? else { return told() };
    tell(context, vec![Command::Indirect { pipeline: snapshot(binding, context)?, arguments, offset: offset.0, listed }])
}

issuing! {
    /// ID3D11DeviceContext::Draw。
    ///
    /// # 契約
    /// - 拒む: 文脈でない
    /// - 後: 並んだ頂点の描画を出す。命令を捨てる文脈なら何もしない @test(sake_d3d11_core::object::binding::tests::issuing::a_draw_carries_the_state) @test(sake::guests d3d11draw::the_default_host_matches_windows)
    Draw((ComObject, DataLength, Index)) = |binding: Binding<'_>, (this, count, first): (ComObject, DataLength, Index)| {
        drawn(&binding, this, (count.0, Order::Run(first.0), Instances::ONE))
    };
    /// ID3D11DeviceContext::DrawIndexed。
    ///
    /// # 契約
    /// - 拒む: 文脈でない
    /// - 後: 番号のバッファの頂点の描画を出す @test(sake_d3d11_core::object::binding::tests::issuing::a_draw_carries_the_state) @test(sake::guests d3d11draw::the_default_host_matches_windows)
    DrawIndexed((ComObject, DataLength, Index, Offset)) = |binding: Binding<'_>, (this, count, first, more): (ComObject, DataLength, Index, Offset)| {
        drawn(&binding, this, (count.0, Order::Listed(first.0, more.0), Instances::ONE))
    };
    /// ID3D11DeviceContext::DrawInstanced。
    ///
    /// # 契約
    /// - 拒む: 文脈でない
    /// - 後: インスタンスごとの描画を出す @test(sake_d3d11_core::object::binding::tests::issuing::a_draw_carries_the_state) @test(sake::guests d3d11instance::the_default_host_matches_windows)
    DrawInstanced((ComObject, DataLength, Number, Index, Index)) = |binding: Binding<'_>, (this, count, instances, first, instance): (ComObject, DataLength, Number, Index, Index)| {
        drawn(&binding, this, (count.0, Order::Run(first.0), Instances { count: instances.0, first: instance.0 }))
    };
    /// ID3D11DeviceContext::DrawIndexedInstanced。
    ///
    /// # 契約
    /// - 拒む: 文脈でない
    /// - 後: インスタンスごとの番号の描画を出す @test(sake_d3d11_core::object::binding::tests::issuing::a_draw_carries_the_state) @test(sake::guests d3d11instance::the_default_host_matches_windows)
    DrawIndexedInstanced((ComObject, DataLength, Number, Index, Offset, Index)) = |binding: Binding<'_>, (this, count, instances, first, more, instance): (ComObject, DataLength, Number, Index, Offset, Index)| {
        drawn(&binding, this, (count.0, Order::Listed(first.0, more.0), Instances { count: instances.0, first: instance.0 }))
    };
    /// ID3D11DeviceContext::DrawInstancedIndirect。
    ///
    /// # 契約
    /// - 拒む: 文脈と資源でない
    /// - 後: 引数のバッファを行う時に読む描画を出す @test(sake_d3d11_core::object::binding::tests::issuing::a_draw_carries_the_state) @test(sake::guests d3d11instance::the_default_host_matches_windows)
    DrawInstancedIndirect((ComObject, ComObject, Index)) = |binding: Binding<'_>, args| indirect(&binding, args, false);
    /// ID3D11DeviceContext::DrawIndexedInstancedIndirect。
    ///
    /// # 契約
    /// - 拒む: 文脈と資源でない
    /// - 後: 引数のバッファを行う時に読む番号の描画を出す @test(sake_d3d11_core::object::binding::tests::issuing::a_draw_carries_the_state) @test(sake::guests d3d11instance::the_default_host_matches_windows)
    DrawIndexedInstancedIndirect((ComObject, ComObject, Index)) = |binding: Binding<'_>, args| indirect(&binding, args, true);
    /// ID3D11DeviceContext::Dispatch。
    ///
    /// # 契約
    /// - 拒む: 文脈でない
    /// - 後: 組の数の計算を出す。組の数は行う時に確かめる @test(sake_d3d11_core::object::binding::tests::issuing::a_draw_carries_the_state) @test(sake::guests d3d11compute::the_default_host_matches_windows)
    Dispatch((ComObject, Number, Number, Number)) = |binding: Binding<'_>, (this, across, down, deep): (ComObject, Number, Number, Number)| {
        let Some(context) = live(binding.objects, this.0)? else { return told() };
        tell(context, vec![Command::Dispatch { pipeline: snapshot(&binding, context)?, groups: [across.0, down.0, deep.0] }])
    };
    /// ID3D11DeviceContext::DispatchIndirect。
    ///
    /// # 契約
    /// - 拒む: 文脈と資源でない
    /// - 後: 引数のバッファを行う時に読む計算を出す @test(sake_d3d11_core::object::binding::tests::issuing::a_draw_carries_the_state) @test(sake::guests d3d11compute::the_default_host_matches_windows)
    DispatchIndirect((ComObject, ComObject, Index)) = |binding: Binding<'_>, (this, buffer, offset): (ComObject, ComObject, Index)| {
        let Some((context, arguments)) = argued(&binding, this, buffer)? else { return told() };
        tell(context, vec![Command::DispatchIndirect { pipeline: snapshot(&binding, context)?, arguments, offset: offset.0 }])
    };
    /// ID3D11DeviceContext::CopyStructureCount。
    ///
    /// # 契約
    /// - 拒む: 文脈と資源と順番の無い見え方でない
    /// - 後: 数えを写す命令を出す @test(sake_d3d11_core::object::binding::tests::issuing::a_draw_carries_the_state) @test(sake::guests d3d11append::the_default_host_matches_windows)
    CopyStructureCount((ComObject, ComObject, Index, ComObject)) = |binding: Binding<'_>, (this, buffer, offset, source): (ComObject, ComObject, Index, ComObject)| {
        let context = lookup::context(binding.objects, this.0)?;
        let (into, _) = resource(binding.objects, buffer.0)?;
        let (view, _) = view_as(binding.objects, source.0, Role::Unordered)?;
        if lookup::detached(binding.objects, context)? {
            return told();
        }
        tell(context, vec![Command::CopyCount { into, offset: offset.0, view }])
    };
}
