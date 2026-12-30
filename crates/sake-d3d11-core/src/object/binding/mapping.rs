//! 資源をゲストのメモリに写す方法 (Map・Unmap) と、遅延コンテキストの列を閉じる FinishCommandList。
//!
//! 写せる資源の中身は初めからゲストのメモリにあるので、直ちの文脈の Map は番地と歩幅を答える。遅延コンテキストの Map は殻に区画を
//! 頼み、Unmap でその中身を番の全体へ書く命令にする (guest/d3d11deferred.golden)。

use sake_save::Save;
use sake_winapi::args::{ComObject, Flags, Index, ValueType};
use sake_winapi::guest::{Guest, Va};
use sake_winapi::step::{Answer, Ask, Halt, Operation, Step};

use super::{Binding, Dropped};
use super::issuing::{held, resource};
use crate::address::Table;
use crate::cases::D3d11CoreCase;
use crate::lives::{Id, Objects, Refused};
use crate::map::{Access, MapTarget, allowed, openable};
use crate::object::Kind;
use crate::object::child::Child;
use crate::object::commands::{Command, Deferred};
use crate::object::lookup::{self, missing};
use crate::object::parts::{Memory, Resource};
use crate::object::resources::root_of;
use crate::recording::{Mapped, Sub, close, discard, reopen};
use crate::resource::Usage;

mod finishing;
mod surfaces;
mod ten;
pub use finishing::{FinishCommandList, Finishing, Sealing};
pub use surfaces::{DescribeSurface, MapSurface, UnmapSurface};
pub use ten::{MapBuffer10, MapLine10, MapPlane10, MapVolume10, UnmapBuffer10, UnmapTexture10};

/// E_INVALIDARG。
const E_INVALIDARG: u32 = 0x8007_0057;
/// E_OUTOFMEMORY。
const E_OUTOFMEMORY: u32 = 0x8007_000E;
/// D3D11_ERROR_DEFERRED_CONTEXT_MAP_WITHOUT_INITIAL_DISCARD。
const MAP_WITHOUT_DISCARD: u32 = 0x887C_0004;
/// D3D11_MAP_WRITE_DISCARD。
const DISCARD: u32 = 4;
/// D3D11_MAP_WRITE_NO_OVERWRITE。
const NO_OVERWRITE: u32 = 5;

/// ゲストから写せる区画を取る頼み。答えは番地で、取れなければ 0。
#[derive(Debug)]
pub struct Reserving(pub u32);

impl Ask for Reserving {
    type Reply = u32;
}

/// 区画を取った後の続き。引数の語を持つ。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct Mapping {
    context: u32,
    resource: u32,
    sub: u32,
    out: u32,
}

/// Map の一歩。
type Stepped = Result<Step<Reserving, Mapping>, Halt>;

/// 文脈 `context` が遅延コンテキストか。
fn deferred(objects: &Objects<Kind>, context: Id) -> Result<bool, Halt> {
    Ok(matches!(&lookup::object_of(objects, context)?.kind, Kind::Child(Child::Deferred(_))))
}

/// 遅延コンテキスト `context`。
fn recording(objects: &mut Objects<Kind>, context: Id) -> Result<&mut Deferred, Halt> {
    let Some(Kind::Child(Child::Deferred(found))) = objects.get_mut(context).map(|object| &mut object.kind) else {
        return Err(missing("遅延コンテキストでないオブジェクト"));
    };
    Ok(found)
}

/// 中身を持つ資源の番号 `id` の、書き換えられる状態。
fn held_mut(objects: &mut Objects<Kind>, id: Id) -> Result<&mut Resource, Halt> {
    let root = root_of(&lookup::object_of(objects, id)?.kind, id);
    let Some(Kind::Child(Child::Resource(found))) = objects.get_mut(root).map(|object| &mut object.kind) else {
        return Err(missing("資源でないオブジェクト"));
    };
    Ok(found)
}

/// 出力先の番地に 0 を書いて `value` を返す。
fn refuse<A, N>(guest: &mut Guest<'_>, out: Va, value: u32) -> Result<Step<A, N>, Halt> {
    guest.write(out, &0u32.to_le_bytes())?;
    Ok(Step::Done(Answer::new(value)))
}

/// 資源の番 `sub` を写し方 `kind`・旗 `flags` で写した番地・行の歩幅・面の歩幅。写せない写し方・旗・番は `None`。
fn located(found: &Resource, (sub, kind, flags): (u32, u32, u32)) -> Result<Option<[u32; 3]>, Halt> {
    if flags != 0 && found.usage == Usage::Staging {
        return Err(Halt::Refused(D3d11CoreCase::MapFlags.into()));
    }
    let part = found.part(sub).filter(|_| flags == 0 && allowed(MapTarget { shape: found.shape, usage: found.usage, cpu: found.cpu }, kind));
    Ok(match (&found.memory, part) {
        (Memory::Guest(base), Some(part)) => Table { base: base.get(), stride: 1 }.at(part.offset).map(|data| [data, part.level.row, part.level.slice]),
        (Memory::Guest(_) | Memory::Host(_), _) => None,
    })
}

/// 領域 `mapped` の中身を番の全体へ書く命令を、遅延コンテキストの列に足す。命令は資源の内の参照を持つ。
fn record_write(objects: &mut Objects<Kind>, guest: &mut Guest<'_>, context: Id, mapped: &Mapped<Va>) -> Result<(), Halt> {
    let len = usize::try_from(mapped.len).map_err(|_| missing("写した領域の長さ"))?;
    let bytes = guest.read_vec(mapped.memory, len)?;
    let part = held(objects, mapped.resource)?.part(mapped.sub).ok_or_else(|| missing("資源の番が無い"))?;
    let command = Command::Write { to: mapped.resource, sub: mapped.sub, region: ([0; 3], part.level.size).into(), bytes };
    objects.hold(mapped.resource).map_err(|why| match why {
        Refused::Full => Halt::Exhausted(kome::Resource::Objects),
        Refused::Missing | Refused::NotHeld => missing("DXGI のオブジェクトが無い"),
    })?;
    recording(objects, context)?.commands.push(command);
    Ok(())
}

/// Map の引数。文脈・資源・番・写し方・旗・出力先。
type Mapped11 = (ComObject, ComObject, Index, ValueType, Flags, Va);

/// 遅延コンテキストの Map。
fn map_deferred(mut binding: Binding<'_>, context: Id, (this, target, sub, kind, flags, out): Mapped11) -> Stepped {
    if flags.0 != 0 {
        return Err(Halt::Refused(D3d11CoreCase::MapFlags.into()));
    }
    let (id, found) = resource(binding.objects, target.0)?;
    let part = found.part(sub.0).filter(|_| found.usage == Usage::Dynamic && matches!(kind.0, DISCARD | NO_OVERWRITE) && allowed(MapTarget { shape: found.shape, usage: found.usage, cpu: found.cpu }, kind.0));
    let Some(part) = part else { return refuse(&mut binding.guest, out, E_INVALIDARG) };
    let [_, _, deep] = part.level.size;
    let len = part.level.bytes(deep).ok_or_else(|| missing("番の大きさ"))?;
    if kind.0 == DISCARD {
        return Ok(Step::Ask(Reserving(len), Mapping { context: this.0, resource: target.0, sub: sub.0, out: out.get() }));
    }
    let Some(memory) = reopen(&mut recording(binding.objects, context)?.maps, Sub { resource: id, sub: sub.0 }) else {
        return refuse(&mut binding.guest, out, MAP_WITHOUT_DISCARD);
    };
    shown(&mut binding.guest, out, memory)
}

/// 遅延コンテキストの写しの番地を書いて S_OK。歩幅は 0。
fn shown<A, N>(guest: &mut Guest<'_>, out: Va, memory: Va) -> Result<Step<A, N>, Halt> {
    guest.write_words(out, &[memory.get(), 0, 0])?;
    Ok(Step::Done(Answer::new(0)))
}

/// ID3D11DeviceContext::Map。
///
/// # 契約
/// - 拒む: 文脈と資源でない、DO_NOT_WAIT を付けた STAGING の写し、遅延コンテキストの旗、書けない出力先
/// - 後: 直ちの文脈は、出力先が NULL なら [`openable`] な DEFAULT のテクスチャの番を開き、他は E_INVALIDARG。写せれば D3D11_MAPPED_SUBRESOURCE に番地・行の歩幅・面の歩幅を書いて S_OK、写せなければ番地にだけ 0 を書いて E_INVALIDARG。遅延コンテキストは、WRITE_DISCARD が新しい区画、その後の WRITE_NO_OVERWRITE が同じ区画を書いて歩幅は 0 @test(sake_d3d11_core::object::binding::tests::mapping::a_dynamic_buffer_is_mapped) @test(sake::guests d3d11deferred::the_default_host_matches_windows)
pub struct Map;

impl Operation for Map {
    type Args = Mapped11;
    type State<'a> = Binding<'a>;
    type Ask = Reserving;
    type Next = Mapping;

    fn start(mut binding: Binding<'_>, args: Self::Args) -> Stepped {
        let (this, target, sub, kind, flags, out) = args;
        let context = lookup::context(binding.objects, this.0)?;
        if deferred(binding.objects, context)? {
            return map_deferred(binding, context, args);
        }
        let (id, found) = resource(binding.objects, target.0)?;
        if out.get() == 0 {
            let access = Access::of(kind.0).filter(|access| openable(found.shape, found.usage, found.cpu, *access));
            if found.part(sub.0).is_none() || flags.0 != 0 || access.is_none() {
                return Ok(Step::Done(Answer::new(E_INVALIDARG)));
            }
            held_mut(binding.objects, id)?.opened.insert(sub.0, kind.0);
            return Ok(Step::Done(Answer::new(0)));
        }
        let Some(words) = located(found, (sub.0, kind.0, flags.0))? else { return refuse(&mut binding.guest, out, E_INVALIDARG) };
        binding.guest.write_words(out, &words)?;
        Ok(Step::Done(Answer::new(0)))
    }

    fn resume(mut binding: Binding<'_>, next: Mapping, address: u32) -> Stepped {
        // 区画が取れなければ、出力先に触らず帳簿も変えない。
        if address == 0 {
            return Ok(Step::Done(Answer::new(E_OUTOFMEMORY)));
        }
        let context = lookup::context(binding.objects, next.context)?;
        let (id, found) = resource(binding.objects, next.resource)?;
        let part = found.part(next.sub).ok_or_else(|| missing("資源の番が無い"))?;
        let [_, _, deep] = part.level.size;
        let len = part.level.bytes(deep).ok_or_else(|| missing("番の大きさ"))?;
        discard(&mut recording(binding.objects, context)?.maps, Sub { resource: id, sub: next.sub }, Va::new(address), len);
        shown(&mut binding.guest, Va::new(next.out), Va::new(address))
    }
}

/// ID3D11DeviceContext::Unmap。
///
/// # 契約
/// - 拒む: 文脈と資源でない、写した領域が読めない
/// - 後: 直ちの文脈は番地を渡さずに開いた番を閉じ、他は何も変えない。遅延コンテキストは写している領域の中身を書く命令を記録する @test(sake_d3d11_core::object::binding::tests::mapping::a_dynamic_buffer_is_mapped) @test(sake::guests d3d11subres::the_default_host_matches_windows)
pub struct Unmap;

impl Operation for Unmap {
    type Args = (ComObject, ComObject, Index);
    type State<'a> = Binding<'a>;
    type Ask = core::convert::Infallible;
    type Next = Dropped;

    fn start(mut binding: Binding<'_>, (this, target, sub): Self::Args) -> Result<Step<core::convert::Infallible, Dropped>, Halt> {
        let context = lookup::context(binding.objects, this.0)?;
        let is_deferred = deferred(binding.objects, context)?;
        let (id, _) = resource(binding.objects, target.0)?;
        if is_deferred {
            let open = close(&mut recording(binding.objects, context)?.maps, Sub { resource: id, sub: sub.0 });
            if let Some(mapped) = open {
                record_write(binding.objects, &mut binding.guest, context, &mapped)?;
            }
        } else {
            held_mut(binding.objects, id)?.opened.remove(&sub.0);
        }
        Ok(Step::Done(Answer::new(0)))
    }

    fn resume(_: Binding<'_>, _: Dropped, never: core::convert::Infallible) -> Result<Step<core::convert::Infallible, Dropped>, Halt> {
        match never {}
    }
}
