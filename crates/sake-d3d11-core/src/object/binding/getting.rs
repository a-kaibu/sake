//! 段の口の物をゲストへ渡す方法。面は一つずつ殻に見せてもらう。

use core::marker::PhantomData;

use sake_num::{Absent, OrAbsent as _};
use sake_save::Save;
use sake_winapi::args::{ComObject, DataLength, Index};
use sake_winapi::guest::Va;
use sake_winapi::step::{Answer, Halt, Operation, Step};

use super::super::lookup;
use super::super::making::{Making, Which};
use super::{Binding, Staged, slots_of};
use crate::address::{Slots, Table};
use crate::cases::D3d11CoreCase;
use crate::faces::Face;
use crate::lives::Id;
use crate::pipeline::{RESOURCES, Slot, WHOLE};

/// 段ごとの定数のバッファの口の数。
const BUFFERS: u32 = 14;
/// 段ごとの標本の取り方の口の数。
const SAMPLERS: u32 = 16;

pub(super) type Got = Result<Step<Making, Handing>, Halt>;

/// 面の番地を待っている出力先と、残りの出力。
#[derive(Clone, Debug, Save)]
pub struct Handing {
    /// 待っている面の番地を書く番地。
    at: Va,
    /// 残りの出力先と物 (後ろから書く)。
    rest: Vec<(Va, Option<Id>)>,
    /// 初めに番地を作る面。
    face: Face,
    /// 答えにする別の面。
    then: Option<Face>,
    /// 物を書き終えた後に書くもの。
    after: Vec<(Va, Vec<u8>)>,
}

/// 渡し方。
#[derive(Clone, Copy)]
pub(super) struct Shown {
    pub(super) face: Face,
    pub(super) then: Option<Face>,
}

/// 残りの出力先 `rest` を順に書く。空の口は NULL を書き、物があれば面を頼んで止まる。
pub(super) fn pour(mut binding: Binding<'_>, mut rest: Vec<(Va, Option<Id>)>, shown: Shown, after: Vec<(Va, Vec<u8>)>) -> Got {
    while let Some((at, bound)) = rest.pop() {
        match bound {
            None => binding.guest.write(at, &0u32.to_le_bytes())?,
            Some(id) => {
                let next = Handing { at, rest, face: shown.face, then: shown.then, after };
                return Ok(Step::Ask(Making { which: Which::Known(id), face: shown.face, then: shown.then }, next));
            }
        }
    }
    for (at, bytes) in after {
        binding.guest.write(at, &bytes)?;
    }
    Ok(Step::Done(Answer::new(0)))
}

/// 番地を書いて、残りを続ける。
pub(super) fn went_on(mut binding: Binding<'_>, next: Handing, address: u32) -> Got {
    binding.guest.write(next.at, &address.to_le_bytes())?;
    pour(binding, next.rest, Shown { face: next.face, then: next.then }, next.after)
}

/// 文脈 `context` の `count` 個の口の物と、`out` から並ぶ出力先。後ろから書けるよう逆順に並べる。
pub(super) fn bound<F: Fn(u32) -> Slot>(binding: &Binding<'_>, context: Id, (out, count): (Va, u32), slot: F) -> Result<Vec<(Va, Option<Id>)>, Halt> {
    let pipeline = lookup::pipeline(binding.objects, context)?;
    let mut places = Vec::new();
    for at in 0..count {
        let place = Table { base: out.get(), stride: 4 }.at(at).filter(|place| *place != 0).ok_or_else(|| Halt::Refused(D3d11CoreCase::BadPointer.into()))?;
        places.push((Va::new(place), pipeline.at(slot(at))));
    }
    places.reverse();
    Ok(places)
}

/// 口 `slot` の物を `out` へ書く出力先。`out` が NULL なら無い。
pub(super) fn single(binding: &Binding<'_>, context: Id, slot: Slot, out: Va) -> Result<Vec<(Va, Option<Id>)>, Halt> {
    if out.get() == 0 {
        return Ok(Vec::new());
    }
    Ok(vec![(out, lookup::pipeline(binding.objects, context)?.at(slot))])
}

/// 出力先が NULL でない語を、後で書くものにする。
pub(super) fn words_at<const N: usize>(writes: [(Va, [u32; N]); 2]) -> Vec<(Va, Vec<u8>)> {
    let mut after = Vec::new();
    for (at, words) in writes {
        if at.get() != 0 {
            after.push((at, bytes(words)));
        }
    }
    after
}

/// 語の並びのバイト。
pub(super) fn bytes<I: IntoIterator<Item = u32>>(words: I) -> Vec<u8> {
    let mut bytes = Vec::new();
    for word in words {
        bytes.extend(word.to_le_bytes());
    }
    bytes
}

/// 定数のバッファを `out` へ、見せる範囲を `firsts` と `counts` へ書く。
fn buffers<S: Staged>(binding: Binding<'_>, (this, start, count, out): (ComObject, u32, u32, Va), (firsts, counts): (Va, Va), shown: Shown) -> Got {
    let context = slots_of(&binding, this, BUFFERS, (start, count))?;
    let places = bound(&binding, context, (out, count), |at| Slot::Constants(S::STAGE, Slots { start, count: 0 }.nth(at)))?;
    let known = &lookup::pipeline(binding.objects, context)?.ranges;
    let mut lists = [Vec::new(), Vec::new()];
    for (slot, _) in (start..BUFFERS).zip(0..count) {
        let range = known.get(&(S::STAGE, slot)).copied().absent(Absent::Unset, [0, WHOLE]);
        for (list, word) in lists.iter_mut().zip(range) {
            list.extend(word.to_le_bytes());
        }
    }
    let after = [firsts, counts].into_iter().zip(lists).filter(|(at, _)| at.get() != 0).collect();
    pour(binding, places, shown, after)
}

/// 標本の取り方を書く。
fn samplers<S: Staged>(binding: Binding<'_>, (this, start, count, out): (ComObject, u32, u32, Va), shown: Shown) -> Got {
    let context = slots_of(&binding, this, SAMPLERS, (start, count))?;
    let places = bound(&binding, context, (out, count), |at| Slot::Sampler(S::STAGE, Slots { start, count: 0 }.nth(at)))?;
    pour(binding, places, shown, Vec::new())
}

/// シェーダの資源の見え方を書く。
fn resources<S: Staged>(binding: Binding<'_>, (this, start, count, out): (ComObject, u32, u32, Va), shown: Shown) -> Got {
    let context = slots_of(&binding, this, RESOURCES, (start, count))?;
    let places = bound(&binding, context, (out, count), |at| Slot::Resource(S::STAGE, Slots { start, count: 0 }.nth(at)))?;
    pour(binding, places, shown, Vec::new())
}

/// 主な面を渡す。
pub(super) const MAIN: Shown = Shown { face: Face::Main, then: None };

/// 主な面を作ってから、D3D10 の面 `face` を渡す。
pub(super) const fn ten(face: Face) -> Shown {
    Shown { face: Face::Main, then: Some(face) }
}

/// 引数が (面, 最初の口, 数, 出力先) の渡し方を並べる。
macro_rules! handing {
    ($($(#[$doc:meta])* $name:ident = $pour:ident($shown:expr);)*) => {$(
        $(#[$doc])*
        pub struct $name<S>(PhantomData<S>);

        impl<S: Staged> Operation for $name<S> {
            type Args = (ComObject, Index, DataLength, Va);
            type State<'a> = Binding<'a>;
            type Ask = Making;
            type Next = Handing;

            fn start(binding: Binding<'_>, (this, start, count, out): Self::Args) -> Got {
                $pour::<S>(binding, (this, start.0, count.0, out), $shown)
            }

            fn resume(binding: Binding<'_>, next: Handing, address: u32) -> Got {
                went_on(binding, next, address)
            }
        }
    )*};
}

/// 範囲を渡さない *GetConstantBuffers。
fn whole<S: Staged>(binding: Binding<'_>, args: (ComObject, u32, u32, Va), shown: Shown) -> Got {
    buffers::<S>(binding, args, (Va::new(0), Va::new(0)), shown)
}

handing! {
    /// ID3D11DeviceContext の *GetConstantBuffers。
    ///
    /// # 契約
    /// - 拒む: 文脈でない、口の外、書けない出力先
    /// - 後: 口のバッファ (参照を一つずつ増やす) か NULL @test(sake_d3d11_core::object::binding::tests::getting_hands_out_each_bound_thing_in_order) @test(sake::guests d3d11slots::the_default_host_matches_windows)
    GetConstantBuffers = whole(MAIN);
    /// ID3D10Device の *GetConstantBuffers。
    ///
    /// # 契約
    /// - 拒む: 文脈にできない面、口の外、書けない出力先
    /// - 後: 口のバッファの D3D10 の面 (参照を一つずつ増やす) か NULL @test(sake::guests d3d10pipe::the_default_host_matches_windows)
    GetConstantBuffers10 = whole(ten(Face::D3d10Buffer));
    /// ID3D11DeviceContext の *GetSamplers。
    ///
    /// # 契約
    /// - 拒む: 文脈でない、口の外、書けない出力先
    /// - 後: 口の状態 (参照を一つずつ増やす) か NULL @test(sake::guests d3d11slots::the_default_host_matches_windows)
    GetSamplers = samplers(MAIN);
    /// ID3D10Device の *GetSamplers。
    ///
    /// # 契約
    /// - 拒む: 文脈にできない面、口の外、書けない出力先
    /// - 後: 口の状態の D3D10 の面 (参照を一つずつ増やす) か NULL @test(sake::guests d3d10pipe::the_default_host_matches_windows)
    GetSamplers10 = samplers(ten(Face::D3d10Sampler));
    /// ID3D11DeviceContext の *GetShaderResources。
    ///
    /// # 契約
    /// - 拒む: 文脈でない、口の外、書けない出力先
    /// - 後: 口の見え方 (参照を一つずつ増やす) か NULL @test(sake::guests d3d11use::the_default_host_matches_windows)
    GetShaderResources = resources(MAIN);
    /// ID3D10Device の *GetShaderResources。
    ///
    /// # 契約
    /// - 拒む: 文脈にできない面、口の外、書けない出力先
    /// - 後: 口の見え方の D3D10 の面 (参照を一つずつ増やす) か NULL @test(sake::guests d3d10pipe::the_default_host_matches_windows)
    GetShaderResources10 = resources(ten(Face::D3d10ShaderView));
}

/// ID3D11DeviceContext1 の *GetConstantBuffers1。
///
/// # 契約
/// - 拒む: 文脈でない、口の外、書けない出力先
/// - 後: 口のバッファ (参照を一つずつ増やす) か NULL と、NULL でない出力先には範囲 (結び付けた範囲が無ければ 0 と 4096) @test(sake_d3d11_core::object::binding::tests::getting_hands_out_each_bound_thing_in_order) @test(sake::guests d3d11slots::the_default_host_matches_windows)
pub struct GetConstantBuffers1<S>(PhantomData<S>);

impl<S: Staged> Operation for GetConstantBuffers1<S> {
    type Args = (ComObject, Index, DataLength, Va, Va, Va);
    type State<'a> = Binding<'a>;
    type Ask = Making;
    type Next = Handing;

    fn start(binding: Binding<'_>, (this, start, count, out, firsts, counts): Self::Args) -> Got {
        buffers::<S>(binding, (this, start.0, count.0, out), (firsts, counts), MAIN)
    }

    fn resume(binding: Binding<'_>, next: Handing, address: u32) -> Got {
        went_on(binding, next, address)
    }
}
