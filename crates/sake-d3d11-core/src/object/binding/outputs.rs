//! 描く先と順番の無い見え方の結び付けと、全ての口を空にする方法。
//!
//! 実機 (guest/d3d11views.golden・d3d11use.golden・d3d11clash.golden・d3d11keyedbind.golden)。

use sake_num::{Absent, OrAbsent as _};
use sake_winapi::args::{ComObject, DataLength, Index};
use sake_winapi::guest::Va;
use sake_winapi::step::{Answer, Halt, Operation, Step};

use super::super::Kind;
use super::super::child::Child;
use super::super::commands::Command;
use super::super::lookup;
use super::super::parts::View;
use super::setting::{Set, done};
use super::{Binding, Dropped, Dropping, Rebinding, attach, locked_out, pointers};
use crate::cases::D3d11CoreCase;
use crate::lives::Id;
use crate::pipeline::{Fit, Placed, Seen, TARGETS, Targets, Unseen, VIEWS, fit};
use crate::view::Role;

/// 今の描く先か見え方を残す数 (D3D11_KEEP_RENDER_TARGETS_AND_DEPTH_STENCIL・D3D11_KEEP_UNORDERED_ACCESS_VIEWS)。
const KEEP: u32 = u32::MAX;

type Bound = Result<Step<Rebinding, Dropped>, Halt>;

/// 見え方の番号の並びと、口の番号。
type Views = Vec<(u32, Option<Seen<Id>>)>;

/// 何も返さない関数の答え。
const fn quiet() -> Bound {
    Ok(Step::Done(Answer::new(0)))
}

/// 番号 `id` の見え方。
pub(in crate::object) fn view_of(objects: &crate::lives::Objects<Kind>, id: Id) -> Option<&View> {
    match objects.get(id).map(|object| &object.kind) {
        Some(Kind::Child(Child::View(view))) => Some(view),
        _ => None,
    }
}

/// 面 `this` の役目 `role` の見え方 (NULL は空)。
fn seen(binding: &Binding<'_>, this: u32, role: Role) -> Result<Option<Seen<Id>>, Halt> {
    if this == 0 {
        return Ok(None);
    }
    let id = binding.objects.id(this).ok_or_else(|| Halt::Refused(D3d11CoreCase::NotObject.into()))?;
    let view = view_of(binding.objects, id).filter(|view| view.role == role).ok_or_else(|| Halt::Refused(D3d11CoreCase::NotView.into()))?;
    // 錠を持たない資源の見え方は、深さを除いて結べない (guest/d3d11keyedbind.golden)。順番の無い見え方は実機が返らない。
    if role != Role::Depth && locked_out(binding, view.resource) {
        return if role == Role::Unordered { Err(Halt::Refused(D3d11CoreCase::KeyedUnheld.into())) } else { Ok(None) };
    }
    Ok(Some((id, *view)))
}

/// 渡された描く先 `list` の `count` 個と深さ `depth`。一緒に結び付けられない組は `None`。
fn drawn(binding: &mut Binding<'_>, (count, list, depth): (u32, Va, ComObject)) -> Result<Option<Targets<Id>>, Halt> {
    if count > TARGETS {
        return Err(Halt::Refused(D3d11CoreCase::TargetCount.into()));
    }
    let list = pointers(&mut binding.guest, list, count)?;
    let mut slots = Vec::new();
    for target in list {
        slots.push(seen(binding, target, Role::Target)?);
    }
    let depth = seen(binding, depth.0, Role::Depth)?;
    let mut parts = Vec::new();
    for (_, view) in slots.iter().chain([&depth]).flatten() {
        let root = binding.objects.get(view.resource).map(|object| super::super::resources::root_of(&object.kind, view.resource));
        let Some(Kind::Child(Child::Resource(resource))) = root.and_then(|root| binding.objects.get(root)).map(|object| &object.kind) else {
            return Err(lookup::missing("資源でないオブジェクト"));
        };
        parts.push((*view, &**resource));
    }
    match fit(&parts).ok_or_else(|| lookup::missing("描く先の番が無い"))? {
        Fit::Together => Ok(Some(Targets { slots, depth, count })),
        Fit::Differ => Ok(None),
        Fit::ReadOnly => Err(Halt::Refused(D3d11CoreCase::ReadOnlyDepth.into())),
    }
}

/// 順番の無い見え方の並び。
fn unordered(binding: &mut Binding<'_>, (start, count, list): (u32, u32, Va)) -> Result<Views, Halt> {
    if !(crate::address::Slots { start, count }).fits(VIEWS) {
        return Err(Halt::Refused(D3d11CoreCase::OutsideSlots.into()));
    }
    let list = pointers(&mut binding.guest, list, count)?;
    let mut slots = Vec::new();
    for (slot, this) in (start..VIEWS).zip(list) {
        slots.push((slot, seen(binding, this, Role::Unordered)?));
    }
    Ok(slots)
}

/// 数えを持つ見え方の、初めの数えを変える命令。`counts` が NULL なら無い。
fn recounts(binding: &mut Binding<'_>, slots: &Views, counts: Va) -> Result<Vec<Command>, Halt> {
    if counts.get() == 0 {
        return Ok(Vec::new());
    }
    let values = pointers(&mut binding.guest, counts, sake_num::len32(slots.len()).absent(Absent::PastEnd, u32::MAX))?;
    let mut commands = Vec::new();
    for (seen, value) in slots.iter().zip(values) {
        if let (_, Some((view, held))) = seen
            && held.counted()
            && value != u32::MAX
        {
            commands.push(Command::Count { view: *view, value });
        }
    }
    Ok(commands)
}

/// 書く口を結び付けた答え `placed` の通りに口を替え、命令と外れた物を殻に頼む。
fn settle(mut binding: Binding<'_>, context: Id, placed: Result<Placed<Id>, Unseen>, commands: Vec<Command>) -> Bound {
    let mut released = Vec::new();
    match placed.map_err(|Unseen| lookup::missing("書く口の見え方が無い"))? {
        Placed::Changes(changes) => {
            for (slot, new) in changes {
                attach(&mut binding, context, slot, new, &mut released)?;
            }
        }
        Placed::Refused(lost) => lookup::pipeline_mut(binding.objects, binding.discarded, context)?.lose(lost),
    }
    Ok(if commands.is_empty() && released.is_empty() { Step::Done(Answer::new(0)) } else { Step::Ask(Rebinding { context, commands, released }, Dropped) })
}

/// 描く先と深さ `drawn` (`None` なら残す) と、順番の無い見え方 `views` (`None` なら残す) を結び付ける。
fn output(binding: Binding<'_>, context: Id, targets: Option<Targets<Id>>, views: Option<Views>, commands: Vec<Command>) -> Bound {
    let objects = &*binding.objects;
    let placed = lookup::pipeline(objects, context)?.output(|id| view_of(objects, id), targets, views);
    settle(binding, context, placed, commands)
}

/// ID3D11DeviceContext::OMSetRenderTargets。
///
/// # 契約
/// - 拒む: 文脈と描く先と深さの見え方でない、8 より多い、読めない番地
/// - 後: 描く先と深さが渡したもので、順番の無い見え方は空。一緒に結び付けられない組は何も変えない @test(sake::guests d3d11views::the_default_host_matches_windows)
pub struct SetRenderTargets;

impl Operation for SetRenderTargets {
    type Args = (ComObject, DataLength, Va, ComObject);
    type State<'a> = Binding<'a>;
    type Ask = Rebinding;
    type Next = Dropped;

    fn start(mut binding: Binding<'_>, (this, count, list, depth): Self::Args) -> Bound {
        let context = lookup::context(binding.objects, this.0)?;
        let Some(targets) = drawn(&mut binding, (count.0, list, depth))? else {
            return quiet();
        };
        output(binding, context, Some(targets), Some(Vec::new()), Vec::new())
    }

    fn resume(_: Binding<'_>, _: Dropped, (): ()) -> Bound {
        quiet()
    }
}

/// ID3D11DeviceContext::OMSetRenderTargetsAndUnorderedAccessViews。
///
/// # 契約
/// - 拒む: 文脈と見え方でない、口の外、読めない番地、錠を持たない順番の無い見え方
/// - 後: KEEP でない側を結び付け、初めの数えを変える @test(sake::guests d3d11views::the_default_host_matches_windows)
pub struct SetRenderTargetsAndViews;

impl Operation for SetRenderTargetsAndViews {
    type Args = (ComObject, DataLength, Va, ComObject, Index, DataLength, Va, Va);
    type State<'a> = Binding<'a>;
    type Ask = Rebinding;
    type Next = Dropped;

    fn start(mut binding: Binding<'_>, (this, count, list, depth, start, many, views, counts): Self::Args) -> Bound {
        let context = lookup::context(binding.objects, this.0)?;
        let targets = if count.0 == KEEP {
            None
        } else {
            let Some(targets) = drawn(&mut binding, (count.0, list, depth))? else {
                return quiet();
            };
            Some(targets)
        };
        let (slots, commands) = if many.0 == KEEP {
            (None, Vec::new())
        } else {
            let slots = unordered(&mut binding, (start.0, many.0, views))?;
            let commands = recounts(&mut binding, &slots, counts)?;
            (Some(slots), commands)
        };
        output(binding, context, targets, slots, commands)
    }

    fn resume(_: Binding<'_>, _: Dropped, (): ()) -> Bound {
        quiet()
    }
}

/// ID3D11DeviceContext::CSSetUnorderedAccessViews。
///
/// # 契約
/// - 拒む: 文脈と順番の無い見え方でない、口の外、読めない番地、錠を持たない見え方
/// - 後: 計算の口がその見え方で、初めの数えを変える @test(sake::guests d3d11use::the_default_host_matches_windows)
pub struct SetUnorderedViews;

impl Operation for SetUnorderedViews {
    type Args = (ComObject, Index, DataLength, Va, Va);
    type State<'a> = Binding<'a>;
    type Ask = Rebinding;
    type Next = Dropped;

    fn start(mut binding: Binding<'_>, (this, start, count, list, counts): Self::Args) -> Bound {
        let context = lookup::context(binding.objects, this.0)?;
        let slots = unordered(&mut binding, (start.0, count.0, list))?;
        let commands = recounts(&mut binding, &slots, counts)?;
        let objects = &*binding.objects;
        let placed = lookup::pipeline(objects, context)?.compute(|id| view_of(objects, id), slots);
        settle(binding, context, placed, commands)
    }

    fn resume(_: Binding<'_>, _: Dropped, (): ()) -> Bound {
        quiet()
    }
}

/// ID3D11DeviceContext::ClearState。
///
/// # 契約
/// - 拒む: 文脈でない
/// - 後: 全ての口が空で、描く範囲と切り抜きが無く、混ぜる係数が 1・覆いが全てのビット・ステンシルの基準が 0 @test(sake_d3d11_core::object::binding::tests::clearing_drops_everything_bound) @test(sake::guests d3d11use::the_default_host_matches_windows)
pub struct ClearState;

impl Operation for ClearState {
    type Args = (ComObject,);
    type State<'a> = Binding<'a>;
    type Ask = Dropping;
    type Next = Dropped;

    fn start(binding: Binding<'_>, (this,): Self::Args) -> Set {
        let context = lookup::context(binding.objects, this.0)?;
        done(lookup::pipeline_mut(binding.objects, binding.discarded, context)?.clear())
    }

    fn resume(_: Binding<'_>, _: Dropped, (): ()) -> Set {
        done(Vec::new())
    }
}

/// ID3D11DeviceContext::Flush — 命令はすぐに終わるので、待つ物は無い。
///
/// # 契約
/// - 拒む: 文脈でない
/// - 後: 何も変えない @test(sake::guests d3d11use::the_default_host_matches_windows)
pub struct Flush;

impl Operation for Flush {
    type Args = (ComObject,);
    type State<'a> = Binding<'a>;
    type Ask = Dropping;
    type Next = Dropped;

    fn start(binding: Binding<'_>, (this,): Self::Args) -> Set {
        lookup::context(binding.objects, this.0)?;
        done(Vec::new())
    }

    fn resume(_: Binding<'_>, _: Dropped, (): ()) -> Set {
        done(Vec::new())
    }
}
