//! 文脈に命令を出す問い合わせの方法と、条件の結び付けと、命令の列の実行。
//!
//! 命令はすぐに終わるので、End の後の答えはいつも出来ている。実機 (guest/d3d11use.golden・d3d11slots.golden・d3d10objects.golden・d3d11deferred.golden)。

use sake_save::Save;
use sake_winapi::args::{Bool32, ComObject};
use sake_winapi::guest::Va;
use sake_winapi::step::{Answer, Halt, Operation, Step};

use super::super::Kind;
use super::super::child::Child;
use super::super::commands::Command;
use super::super::lookup::{self, missing};
use super::super::making::Making;
use super::getting::{Got, Handing, MAIN, Shown, bytes, pour, single, ten, went_on};
use super::setting::{Set, done};
use super::{Binding, Dropped, Dropping, Rebinding, attach};
use crate::cases::D3d11CoreCase;
use crate::faces::Face;
use crate::lives::{Id, Objects};
use crate::pipeline::Slot;
use crate::query::Query;

/// 面 `this` の問い合わせの番号と状態。
pub(crate) fn query_at(objects: &Objects<Kind>, this: u32) -> Result<(Id, &Query), Halt> {
    let id = objects.id(this).ok_or_else(|| Halt::Refused(D3d11CoreCase::NotObject.into()))?;
    let Kind::Child(Child::Query(query)) = &lookup::object_of(objects, id)?.kind else {
        return Err(Halt::Refused(D3d11CoreCase::NotQuery.into()));
    };
    Ok((id, query))
}

/// 問い合わせ `id` の装置の直ちの文脈。
fn immediate(objects: &Objects<Kind>, id: Id) -> Result<Id, Halt> {
    let device = objects.above(id, |kind| matches!(kind, Kind::Device(_))).ok_or_else(|| missing("DXGI のオブジェクトの持ち主に装置が無い"))?;
    lookup::object_of(objects, device)?.held().first().copied().ok_or_else(|| missing("装置の直ちの文脈が無い"))
}

/// 命令を出す。
pub(super) type Told = Result<Step<Rebinding, Dropped>, Halt>;

/// 文脈 `context` に命令 `commands` を出してもらう。
pub(super) const fn tell(context: Id, commands: Vec<Command>) -> Told {
    Ok(Step::Ask(Rebinding { context, commands, released: Vec::new() }, Dropped))
}

/// 命令を出し終えた。
pub(super) const fn told() -> Told {
    Ok(Step::Done(Answer::new(0)))
}

/// 文脈の Begin と End の操作。
macro_rules! asynchronous {
    ($($(#[$doc:meta])* $name:ident = $command:ident;)*) => {$(
        $(#[$doc])*
        pub struct $name;

        impl Operation for $name {
            type Args = (ComObject, ComObject);
            type State<'a> = Binding<'a>;
            type Ask = Rebinding;
            type Next = Dropped;

            fn start(binding: Binding<'_>, (this, query): Self::Args) -> Told {
                let context = lookup::context(binding.objects, this.0)?;
                let (id, _) = query_at(binding.objects, query.0)?;
                tell(context, vec![Command::$command(id)])
            }

            fn resume(_: Binding<'_>, _: Dropped, (): ()) -> Told {
                told()
            }
        }
    )*};
}

asynchronous! {
    /// ID3D11DeviceContext::Begin。
    ///
    /// # 契約
    /// - 拒む: 文脈と問い合わせでない
    /// - 後: End まで答えが無くなる @test(sake_d3d11_core::object::binding::tests::queries::begin_and_end_tell_the_context) @test(sake::guests d3d11use::the_default_host_matches_windows)
    Begin = Begin;
    /// ID3D11DeviceContext::End。
    ///
    /// # 契約
    /// - 拒む: 文脈と問い合わせでない
    /// - 後: 答えが出来る。時刻の答えは今の時計 @test(sake_d3d11_core::object::binding::tests::queries::begin_and_end_tell_the_context) @test(sake::guests d3d11use::the_default_host_matches_windows)
    End = End;
}

/// ID3D10Asynchronous の Begin と End の操作。
macro_rules! asynchronous10 {
    ($($(#[$doc:meta])* $name:ident = $command:ident;)*) => {$(
        $(#[$doc])*
        pub struct $name;

        impl Operation for $name {
            type Args = (ComObject,);
            type State<'a> = Binding<'a>;
            type Ask = Rebinding;
            type Next = Dropped;

            fn start(binding: Binding<'_>, (this,): Self::Args) -> Told {
                let (id, _) = query_at(binding.objects, this.0)?;
                tell(immediate(binding.objects, id)?, vec![Command::$command(id)])
            }

            fn resume(_: Binding<'_>, _: Dropped, (): ()) -> Told {
                told()
            }
        }
    )*};
}

asynchronous10! {
    /// ID3D10Asynchronous::Begin。
    ///
    /// # 契約
    /// - 拒む: 問い合わせでない
    /// - 後: 装置の直ちの文脈の Begin と同じ @test(sake_d3d11_core::object::binding::tests::queries::begin_and_end_tell_the_context) @test(sake::guests d3d10objects::the_default_host_matches_windows)
    Begin10 = Begin;
    /// ID3D10Asynchronous::End。
    ///
    /// # 契約
    /// - 拒む: 問い合わせでない
    /// - 後: 装置の直ちの文脈の End と同じ @test(sake_d3d11_core::object::binding::tests::queries::begin_and_end_tell_the_context) @test(sake::guests d3d10objects::the_default_host_matches_windows)
    End10 = End;
}

/// ID3D11DeviceContext::SetPredication。
///
/// # 契約
/// - 拒む: 文脈と条件でない
/// - 後: 条件 (NULL なら空) と、描かない時の値が渡した語 @test(sake_d3d11_core::object::binding::tests::queries::a_predication_is_read_back) @test(sake::guests d3d11slots::the_default_host_matches_windows)
pub struct SetPredication;

impl Operation for SetPredication {
    type Args = (ComObject, ComObject, Bool32);
    type State<'a> = Binding<'a>;
    type Ask = Dropping;
    type Next = Dropped;

    fn start(mut binding: Binding<'_>, (this, predicate, value): Self::Args) -> Set {
        let context = lookup::context(binding.objects, this.0)?;
        let new = if predicate.0 == 0 {
            None
        } else {
            let (id, query) = query_at(binding.objects, predicate.0)?;
            if !query.predicate() {
                return Err(Halt::Refused(D3d11CoreCase::NotQuery.into()));
            }
            Some(id)
        };
        lookup::pipeline_mut(binding.objects, binding.discarded, context)?.expected = value.0;
        let mut released = Vec::new();
        attach(&mut binding, context, Slot::Condition, new, &mut released)?;
        done(released)
    }

    fn resume(_: Binding<'_>, _: Dropped, (): ()) -> Set {
        done(Vec::new())
    }
}

/// 条件と、描かない時の値を書く。
fn predication(binding: Binding<'_>, (this, out, value): (ComObject, Va, Va), shown: Shown) -> Got {
    let context = lookup::context(binding.objects, this.0)?;
    let places = single(&binding, context, Slot::Condition, out, shown)?;
    let known = lookup::pipeline(binding.objects, context)?.expected;
    let after = if value.get() == 0 { Vec::new() } else { vec![(value, bytes([known]))] };
    pour(binding, places, after)
}

/// 条件の取り出しの操作。
macro_rules! predicating {
    ($($(#[$doc:meta])* $name:ident = $shown:expr;)*) => {$(
        $(#[$doc])*
        pub struct $name;

        impl Operation for $name {
            type Args = (ComObject, Va, Va);
            type State<'a> = Binding<'a>;
            type Ask = Making;
            type Next = Handing;

            fn start(binding: Binding<'_>, args: Self::Args) -> Got {
                predication(binding, args, $shown)
            }

            fn resume(binding: Binding<'_>, next: Handing, address: u32) -> Got {
                went_on(binding, next, address)
            }
        }
    )*};
}

predicating! {
    /// ID3D11DeviceContext::GetPredication。
    ///
    /// # 契約
    /// - 拒む: 文脈でないか、書けない出力先
    /// - 後: NULL でない出力先に、条件 (参照を一つ増やす) か NULL と、描かない時の値を書く @test(sake_d3d11_core::object::binding::tests::queries::a_predication_is_read_back) @test(sake::guests d3d11slots::the_default_host_matches_windows)
    GetPredication = MAIN;
    /// ID3D10Device::GetPredication。
    ///
    /// # 契約
    /// - 拒む: 文脈にできない面か、書けない出力先
    /// - 後: D3D11 と同じで、条件は ID3D10Predicate の面 @test(sake::guests d3d10objects::the_default_host_matches_windows)
    GetPredication10 = ten(Face::D3d10Query);
}

/// 命令の列を出し終えた後。
#[derive(Clone, Debug, Save)]
pub struct Executing {
    /// 出した文脈。
    context: Id,
    /// 文脈の状態を残すか。
    restore: bool,
}

/// ID3D11DeviceContext::ExecuteCommandList。
///
/// # 契約
/// - 拒む: 文脈とコマンドリストでない
/// - 後: 直ちの文脈は列の命令を順に行い、遅延コンテキストは列の命令を記録する。`restore` が偽なら、その後でその文脈の状態は初めのものになる @test(sake_d3d11_core::object::binding::tests::queries::a_command_list_runs_before_the_state_is_forgotten) @test(sake::guests d3d11deferred::the_default_host_matches_windows)
pub struct ExecuteCommandList;

impl Operation for ExecuteCommandList {
    type Args = (ComObject, ComObject, Bool32);
    type State<'a> = Binding<'a>;
    type Ask = Rebinding;
    type Next = Executing;

    fn start(binding: Binding<'_>, (this, list, restore): Self::Args) -> Result<Step<Rebinding, Executing>, Halt> {
        let context = lookup::context(binding.objects, this.0)?;
        let id = binding.objects.id(list.0).ok_or_else(|| Halt::Refused(D3d11CoreCase::NotObject.into()))?;
        let Kind::Child(Child::List(commands)) = &lookup::object_of(binding.objects, id)?.kind else {
            return Err(Halt::Refused(D3d11CoreCase::NotCommandList.into()));
        };
        let commands = commands.to_vec();
        Ok(Step::Ask(Rebinding { context, commands, released: Vec::new() }, Executing { context, restore: restore.0 != 0 }))
    }

    fn resume(binding: Binding<'_>, next: Executing, (): ()) -> Result<Step<Rebinding, Executing>, Halt> {
        if next.restore {
            return Ok(Step::Done(Answer::new(0)));
        }
        let released = lookup::pipeline_mut(binding.objects, binding.discarded, next.context)?.clear();
        if released.is_empty() {
            return Ok(Step::Done(Answer::new(0)));
        }
        Ok(Step::Ask(Rebinding { context: next.context, commands: Vec::new(), released }, Executing { restore: true, ..next }))
    }
}
