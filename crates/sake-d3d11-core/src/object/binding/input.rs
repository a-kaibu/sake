//! 頂点と番号のバッファと流し出す先の結び付けと取り出し。
//!
//! 実機 (guest/d3d11slots.golden): 歩幅・ずれ・形はどの値も持つ。同じバッファを流し出す先と頂点か番号の口の両方には結び付けず、
//! 流し出す先が勝つ。先に流し出す先なら頂点と番号の口は空になって語だけを持ち、後からなら語も 0 に戻る。

use sake_num::{Absent, OrAbsent as _};
use sake_winapi::args::{ComObject, DataLength, DxgiFormat, Index, Offset};
use sake_winapi::guest::Va;
use sake_winapi::step::{Halt, Operation};

use super::super::lookup;
use super::super::making::Making;
use super::getting::{Got, Handing, MAIN, Shown, bound, bytes, pour, single, ten, went_on, words_at};
use super::setting::{Set, done};
use super::{Binding, Dropped, Dropping, attach, buffer, pointers, slots_of};
use crate::address::Slots;
use crate::faces::Face;
use crate::lives::Id;
use crate::pipeline::{STREAMS, Slot};

/// 頂点のバッファの口の数 (D3D11_IA_VERTEX_INPUT_RESOURCE_SLOT_COUNT)。
const VERTICES: u32 = 32;
/// 頂点のバッファにする旗 (D3D11_BIND_VERTEX_BUFFER)。
const VERTEX: u32 = 1;
/// 番号のバッファにする旗 (D3D11_BIND_INDEX_BUFFER)。
const INDEX: u32 = 2;
/// 流し出す先にする旗 (D3D11_BIND_STREAM_OUTPUT)。
const STREAM: u32 = 0x10;

/// 読む口に結び付ける、面 `this` のバッファ。流し出す先に結び付けたものは空。
fn readable(binding: &Binding<'_>, context: Id, this: u32, bind: u32) -> Result<Option<Id>, Halt> {
    let Some(id) = buffer(binding, this, bind)? else {
        return Ok(None);
    };
    let streamed = lookup::pipeline(binding.objects, context)?.streamed(id);
    Ok(if streamed { None } else { Some(id) })
}

/// 頂点のバッファを歩幅とずれと共に結び付ける。`limit` は数を切り詰める口の数。
fn set_vertices(mut binding: Binding<'_>, (this, start, count): (ComObject, u32, u32), (list, strides, offsets): (Va, Va, Va)) -> Set {
    let context = slots_of(&binding, this, VERTICES, (start, count))?;
    let list = pointers(&mut binding.guest, list, count)?;
    let strides = pointers(&mut binding.guest, strides, count)?;
    let offsets = pointers(&mut binding.guest, offsets, count)?;
    let mut released = Vec::new();
    for ((slot, this), (stride, offset)) in (start..VERTICES).zip(list).zip(strides.into_iter().zip(offsets)) {
        let new = readable(&binding, context, this, VERTEX)?;
        lookup::pipeline_mut(binding.objects, binding.discarded, context)?.vertices.insert(slot, [stride, offset]);
        attach(&mut binding, context, Slot::Vertex(slot), new, &mut released)?;
    }
    done(released)
}

/// 頂点のバッファと歩幅とずれを書く。
fn get_vertices(binding: Binding<'_>, (this, start, count): (ComObject, u32, u32), (out, strides, offsets): (Va, Va, Va), shown: Shown) -> Got {
    let context = slots_of(&binding, this, VERTICES, (start, count))?;
    let places = if out.get() == 0 { Vec::new() } else { bound(&binding, context, (out, count), shown, |at| Slot::Vertex(Slots { start, count: 0 }.nth(at)))? };
    let known = &lookup::pipeline(binding.objects, context)?.vertices;
    let mut lists = [Vec::new(), Vec::new()];
    for (slot, _) in (start..VERTICES).zip(0..count) {
        let words = known.get(&slot).copied().absent(Absent::Unset, [0; 2]);
        for (list, word) in lists.iter_mut().zip(words) {
            list.extend(word.to_le_bytes());
        }
    }
    let after = [strides, offsets].into_iter().zip(lists).filter(|(at, _)| at.get() != 0).collect();
    pour(binding, places, after)
}

/// 番号のバッファと形とずれを書く。
fn get_index(binding: Binding<'_>, (this, out, format, offset): (ComObject, Va, Va, Va), shown: Shown) -> Got {
    let context = lookup::context(binding.objects, this.0)?;
    let places = single(&binding, context, Slot::Index, out, shown)?;
    let [known_format, known_offset] = lookup::pipeline(binding.objects, context)?.index;
    let after = words_at([(format, [known_format]), (offset, [known_offset])]);
    pour(binding, places, after)
}

/// 流し出す先を書く。NULL でない `offsets` には、付いた口なら全てのビット、空の口なら 0。
fn get_streams(binding: Binding<'_>, (this, count, out): (ComObject, u32, Va), offsets: Va, shown: Shown) -> Got {
    let context = slots_of(&binding, this, STREAMS, (0, count))?;
    let places = bound(&binding, context, (out, count), shown, Slot::Stream)?;
    let mut after = Vec::new();
    if offsets.get() != 0 {
        let pipeline = lookup::pipeline(binding.objects, context)?;
        let mut words = Vec::new();
        for at in 0..count {
            words.push(if pipeline.at(Slot::Stream(at)).is_some() { u32::MAX } else { 0 });
        }
        after.push((offsets, bytes(words)));
    }
    pour(binding, places, after)
}

/// ID3D11DeviceContext::IASetVertexBuffers。
///
/// # 契約
/// - 拒む: 文脈と頂点のバッファでない、口の外、読めない番地
/// - 後: 口がそのバッファ (NULL と流し出す先に結び付けたものは空) と歩幅とずれ @test(sake_d3d11_core::object::binding::tests::a_streamed_buffer_is_not_read) @test(sake::guests d3d11slots::the_default_host_matches_windows)
pub struct SetVertexBuffers;

impl Operation for SetVertexBuffers {
    type Args = (ComObject, Index, DataLength, Va, Va, Va);
    type State<'a> = Binding<'a>;
    type Ask = Dropping;
    type Next = Dropped;

    fn start(binding: Binding<'_>, (this, start, count, list, strides, offsets): Self::Args) -> Set {
        set_vertices(binding, (this, start.0, count.0), (list, strides, offsets))
    }

    fn resume(_: Binding<'_>, _: Dropped, (): ()) -> Set {
        done(Vec::new())
    }
}

/// ID3D10Device::IASetVertexBuffers。
///
/// # 契約
/// - 拒む: 装置でない、頂点のバッファでない、口の外、読めない番地
/// - 後: 装置の段階の持つ口の数を越える分は捨てる @test(sake::guests d3d10pipe::the_default_host_matches_windows)
pub struct SetVertexBuffers10;

impl Operation for SetVertexBuffers10 {
    type Args = (ComObject, Index, DataLength, Va, Va, Va);
    type State<'a> = Binding<'a>;
    type Ask = Dropping;
    type Next = Dropped;

    fn start(binding: Binding<'_>, (this, start, count, list, strides, offsets): Self::Args) -> Set {
        let (_, device) = lookup::device(binding.objects, this.0)?;
        let shown = Slots { start: start.0, count: count.0 }.clipped(device.vertex_slots());
        set_vertices(binding, (this, start.0, shown), (list, strides, offsets))
    }

    fn resume(_: Binding<'_>, _: Dropped, (): ()) -> Set {
        done(Vec::new())
    }
}

/// ID3D11DeviceContext::IASetIndexBuffer。
///
/// # 契約
/// - 拒む: 文脈と番号のバッファでない
/// - 後: 口がそのバッファ (NULL と流し出す先に結び付けたものは空) と形とずれ @test(sake::guests d3d11slots::the_default_host_matches_windows)
pub struct SetIndexBuffer;

impl Operation for SetIndexBuffer {
    type Args = (ComObject, ComObject, DxgiFormat, Offset);
    type State<'a> = Binding<'a>;
    type Ask = Dropping;
    type Next = Dropped;

    fn start(mut binding: Binding<'_>, (this, index, format, offset): Self::Args) -> Set {
        let context = lookup::context(binding.objects, this.0)?;
        let new = readable(&binding, context, index.0, INDEX)?;
        lookup::pipeline_mut(binding.objects, binding.discarded, context)?.index = [format.0, offset.0];
        let mut released = Vec::new();
        attach(&mut binding, context, Slot::Index, new, &mut released)?;
        done(released)
    }

    fn resume(_: Binding<'_>, _: Dropped, (): ()) -> Set {
        done(Vec::new())
    }
}

/// ID3D11DeviceContext::SOSetTargets。
///
/// # 契約
/// - 拒む: 文脈と流し出す先のバッファでない、口の外、読めない番地
/// - 後: 流し出す先が並びのバッファで、同じバッファの付いた頂点と番号の口は空。同じバッファが二つあれば何も変えない @test(sake_d3d11_core::object::binding::tests::a_streamed_buffer_is_not_read) @test(sake::guests d3d11slots::the_default_host_matches_windows)
pub struct SetStreamTargets;

impl Operation for SetStreamTargets {
    type Args = (ComObject, DataLength, Va, Va);
    type State<'a> = Binding<'a>;
    type Ask = Dropping;
    type Next = Dropped;

    fn start(mut binding: Binding<'_>, (this, count, list, offsets): Self::Args) -> Set {
        let context = slots_of(&binding, this, STREAMS, (0, count.0))?;
        let mut new = Vec::new();
        for this in pointers(&mut binding.guest, list, count.0)? {
            let id = buffer(&binding, this, STREAM)?;
            if id.is_some() && new.contains(&id) {
                return done(Vec::new());
            }
            new.push(id);
        }
        if offsets.get() != 0 {
            pointers(&mut binding.guest, offsets, count.0)?;
        }
        let changes = lookup::pipeline_mut(binding.objects, binding.discarded, context)?.stream(&new);
        let mut released = Vec::new();
        for (slot, new) in changes {
            attach(&mut binding, context, slot, new, &mut released)?;
        }
        done(released)
    }

    fn resume(_: Binding<'_>, _: Dropped, (): ()) -> Set {
        done(Vec::new())
    }
}

/// 引数の組と取り出し方を並べる。
macro_rules! getters {
    ($($(#[$doc:meta])* $name:ident: $args:ty = |$binding:ident, $pattern:pat_param| $start:expr;)*) => {$(
        $(#[$doc])*
        pub struct $name;

        impl Operation for $name {
            type Args = $args;
            type State<'a> = Binding<'a>;
            type Ask = Making;
            type Next = Handing;

            fn start($binding: Binding<'_>, $pattern: Self::Args) -> Got {
                $start
            }

            fn resume(binding: Binding<'_>, next: Handing, address: u32) -> Got {
                went_on(binding, next, address)
            }
        }
    )*};
}

getters! {
    /// ID3D11DeviceContext::IAGetVertexBuffers。
    ///
    /// # 契約
    /// - 拒む: 文脈でない、口の外、書けない出力先
    /// - 後: NULL でない出力先に、口のバッファ (参照を一つずつ増やす) か NULL と、歩幅とずれ @test(sake::guests d3d11slots::the_default_host_matches_windows)
    GetVertexBuffers: (ComObject, Index, DataLength, Va, Va, Va) = |binding, (this, start, count, out, strides, offsets)| get_vertices(binding, (this, start.0, count.0), (out, strides, offsets), MAIN);
    /// ID3D10Device::IAGetVertexBuffers。
    ///
    /// # 契約
    /// - 拒む: 文脈にできない面、口の外、書けない出力先
    /// - 後: バッファは D3D10 の面 @test(sake::guests d3d10pipe::the_default_host_matches_windows)
    GetVertexBuffers10: (ComObject, Index, DataLength, Va, Va, Va) = |binding, (this, start, count, out, strides, offsets)| get_vertices(binding, (this, start.0, count.0), (out, strides, offsets), ten(Face::D3d10Buffer));
    /// ID3D11DeviceContext::IAGetIndexBuffer。
    ///
    /// # 契約
    /// - 拒む: 文脈でないか、書けない出力先
    /// - 後: NULL でない出力先に、口のバッファ (参照を一つ増やす) か NULL と、形とずれ @test(sake::guests d3d11slots::the_default_host_matches_windows)
    GetIndexBuffer: (ComObject, Va, Va, Va) = |binding, args| get_index(binding, args, MAIN);
    /// ID3D10Device::IAGetIndexBuffer。
    ///
    /// # 契約
    /// - 拒む: 文脈にできない面か、書けない出力先
    /// - 後: バッファは D3D10 の面 @test(sake::guests d3d10pipe::the_default_host_matches_windows)
    GetIndexBuffer10: (ComObject, Va, Va, Va) = |binding, args| get_index(binding, args, ten(Face::D3d10Buffer));
    /// ID3D11DeviceContext::SOGetTargets。
    ///
    /// # 契約
    /// - 拒む: 文脈でない、口の外、書けない出力先
    /// - 後: 流し出す先のバッファ (参照を一つずつ増やす) か NULL @test(sake::guests d3d11slots::the_default_host_matches_windows)
    GetStreamTargets: (ComObject, DataLength, Va) = |binding, (this, count, out)| get_streams(binding, (this, count.0, out), Va::new(0), MAIN);
    /// ID3D10Device::SOGetTargets。
    ///
    /// # 契約
    /// - 拒む: 文脈にできない面、口の外、書けない出力先
    /// - 後: バッファは D3D10 の面で、NULL でないずれの出力先には付いた口なら全てのビット @test(sake::guests d3d10pipe::the_default_host_matches_windows)
    GetStreamTargets10: (ComObject, DataLength, Va, Va) = |binding, (this, count, out, offsets)| get_streams(binding, (this, count.0, out), offsets, ten(Face::D3d10Buffer));
}
