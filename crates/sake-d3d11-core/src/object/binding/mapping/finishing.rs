//! ID3D11DeviceContext::FinishCommandList。閉じていない写しを書く命令にし、写した区画を返し、記録した列のオブジェクトを作る。

use std::rc::Rc;

use sake_save::Save;
use sake_winapi::args::{Bool32, ComObject};
use sake_winapi::guest::Va;
use sake_winapi::step::{Answer, Ask, Halt, Operation, Step};

use super::{deferred, record_write, recording, refuse};
use super::super::Binding;
use crate::cases::D3d11CoreCase;
use crate::faces::Face;
use crate::lives::Id;
use crate::object::Kind;
use crate::object::child::Child;
use crate::object::lookup::{self, missing};
use crate::object::making::{Making, Which};

/// DXGI_ERROR_INVALID_CALL。
const INVALID_CALL: u32 = 0x887A_0001;

/// 列を閉じるための頼み。
#[derive(Debug)]
pub enum Sealing {
    /// 写した区画を返す。
    Free(Vec<Va>),
    /// 列のオブジェクトの面を見せる。
    Show(Making),
    /// 状態から外れた物の内の参照を手放す。
    Drop(Vec<Id>),
}

impl Ask for Sealing {
    type Reply = u32;
}

/// 列を閉じる途中。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
enum Stage {
    Freed,
    Shown,
    Dropped,
}

/// 続き。引数の語を持つ。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct Finishing {
    stage: Stage,
    context: u32,
    restore: u32,
    out: u32,
}

/// 一歩。
type Sealed = Result<Step<Sealing, Finishing>, Halt>;

/// ID3D11DeviceContext::FinishCommandList。
///
/// # 契約
/// - 拒む: 文脈でないか、出力先が NULL か書けない
/// - 後: 直ちの文脈は NULL を書いて DXGI_ERROR_INVALID_CALL。遅延コンテキストは、閉じていない写しも書く命令にして、記録した命令の列を書いて S_OK。写した区画は返し、`restore` が偽なら文脈の状態は初めのものになる @test(sake_d3d11_core::object::binding::tests::mapping::a_finished_list_returns_the_regions) @test(sake::guests d3d11deferred::the_default_host_matches_windows)
pub struct FinishCommandList;

impl Operation for FinishCommandList {
    type Args = (ComObject, Bool32, Va);
    type State<'a> = Binding<'a>;
    type Ask = Sealing;
    type Next = Finishing;

    fn start(mut binding: Binding<'_>, (this, restore, out): Self::Args) -> Sealed {
        let context = lookup::context(binding.objects, this.0)?;
        if out.get() == 0 {
            return Err(Halt::Refused(D3d11CoreCase::BadPointer.into()));
        }
        if !deferred(binding.objects, context)? {
            return refuse(&mut binding.guest, out, INVALID_CALL);
        }
        let maps = core::mem::take(&mut recording(binding.objects, context)?.maps);
        let mut regions = Vec::new();
        for mapped in maps {
            if mapped.open {
                record_write(binding.objects, &mut binding.guest, context, &mapped)?;
            }
            regions.push(mapped.memory);
        }
        let next = Finishing { stage: Stage::Freed, context: this.0, restore: restore.0, out: out.get() };
        Ok(Step::Ask(Sealing::Free(regions), next))
    }

    fn resume(mut binding: Binding<'_>, next: Finishing, reply: u32) -> Sealed {
        let context = lookup::context(binding.objects, next.context)?;
        match next.stage {
            Stage::Freed => {
                let device = binding.objects.above(context, |kind| matches!(kind, Kind::Device(_))).ok_or_else(|| missing("文脈の装置が無い"))?;
                let commands = core::mem::take(&mut recording(binding.objects, context)?.commands);
                let which = Which::New { kind: Box::new(Kind::Child(Child::List(Rc::new(commands)))), parents: vec![device], held: Vec::new() };
                Ok(Step::Ask(Sealing::Show(Making { which, face: Face::Main, then: None }), Finishing { stage: Stage::Shown, ..next }))
            }
            Stage::Shown => {
                binding.guest.write(Va::new(next.out), &reply.to_le_bytes())?;
                if next.restore != 0 {
                    return Ok(Step::Done(Answer::new(0)));
                }
                let held = lookup::pipeline_mut(binding.objects, binding.discarded, context)?.clear();
                Ok(Step::Ask(Sealing::Drop(held), Finishing { stage: Stage::Dropped, ..next }))
            }
            Stage::Dropped => Ok(Step::Done(Answer::new(0))),
        }
    }
}
