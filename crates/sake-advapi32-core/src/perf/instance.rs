//! インスタンスの塊を作って値を書き、消す。

use sake_kernel32_core::ctype::lower;
use sake_save::Save;
use sake_winapi::alloc::{Allocate, Release};
use sake_winapi::args::{Handle, Number, TextIn, Wide};
use sake_winapi::error::WinError;
use sake_winapi::guest::{Guest, Va};
use sake_winapi::portable::LargeInteger;
use sake_winapi::step::{Answer, Halt, Operation, Step};

use super::provider::Providing;
use super::{Contents, HEADER, Instance, Kind, Perf, SLOT, SetId, instance_size, refusal};
use crate::cases::PerfCase;

/// ERROR_INVALID_PARAMETER。
const INVALID: u32 = 87;
/// ERROR_NOT_FOUND。
const NOT_FOUND: u32 = 1168;
/// 名前の長さの上限 (単位)。
const MAX_NAME: u32 = 0x8000;

/// 二つのインスタンスの名前が同じか。ASCII の大小は区別しない。
///
/// # Errors
/// ASCII でない文字の大小だけが違う名前は、実機の扱いを測っていないので止まる。
fn same_name(a: &[u16], b: &[u16]) -> Result<bool, Halt> {
    if a.len() != b.len() {
        return Ok(false);
    }
    let mut case_only = false;
    for (left, right) in a.iter().zip(b) {
        if ascii_folded(*left) != ascii_folded(*right) {
            if lower(*left) != lower(*right) {
                return Ok(false);
            }
            case_only = true;
        }
    }
    if case_only { Err(refusal(PerfCase::NameCase)) } else { Ok(true) }
}

/// ASCII の大文字を小文字にした単位。
fn ascii_folded(unit: u16) -> u16 {
    if (u16::from(b'A')..=u16::from(b'Z')).contains(&unit) { unit | 0x20 } else { unit }
}

/// PerfCreateInstance の続き。塊を受け取ってから書く中身。
#[derive(Clone, Debug, Save)]
pub struct Creating {
    provider: u32,
    set: SetId,
    name: Vec<u16>,
    id: u32,
}

/// NULL を返し、最後のエラーを `code` にする。
const fn refused(error: WinError) -> Step<Allocate, Creating> {
    Step::Done(Answer::fail(error, 0))
}

/// UTF-16 の文字列を終わりの 0 の手前まで読む。
fn read_name(guest: &mut Guest<'_>, at: Va) -> Result<Vec<u16>, Halt> {
    let mut name = Vec::new();
    for index in 0..MAX_NAME {
        let unit = u16::from_le_bytes(guest.read(Va::new(at.get().wrapping_add(index.wrapping_mul(2))))?);
        if unit == 0 {
            return Ok(name);
        }
        name.push(unit);
    }
    Err(refusal(PerfCase::LongName))
}

/// PerfCreateInstance(Provider, CounterSetGuid, Name, Id)。
pub struct CreateInstance;

impl Operation for CreateInstance {
    type Args = (Handle, Va, TextIn<Wide>, Number);
    type State<'a> = Providing<'a>;
    type Ask = Allocate;
    type Next = Creating;

    fn start(state: Providing<'_>, (provider, set, name, id): Self::Args) -> Result<Step<Allocate, Creating>, Halt> {
        let Providing { perf, mut guest } = state;
        if provider.0 == 0 || set.get() == 0 || name.va().get() == 0 {
            return Ok(refused(WinError::INVALID_PARAMETER));
        }
        let held = perf.providers.get(&provider.0).ok_or(refusal(PerfCase::UnknownProvider))?;
        let set: SetId = guest.read(set)?;
        let Some(counters) = held.sets.get(&set) else { return Ok(refused(WinError::code::<1168>())) };
        let name = read_name(&mut guest, name.va())?;
        for instance in perf.instances.values() {
            if instance.owner == provider.0 && instance.set == set && instance.id == id.0 && same_name(&instance.name, &name)? {
                return Ok(refused(WinError::code::<183>()));
            }
        }
        let size = instance_size(Contents { counters: counters.len(), units: name.len() }).ok_or(refusal(PerfCase::LongName))?;
        Ok(Step::Ask(Allocate(vec![size]), Creating { provider: provider.0, set, name, id: id.0 }))
    }

    fn resume(state: Providing<'_>, next: Creating, blocks: Option<Vec<u32>>) -> Result<Step<Allocate, Creating>, Halt> {
        let Providing { perf, mut guest } = state;
        let Some(blocks) = blocks else { return Ok(refused(WinError::code::<8>())) };
        let Some(block) = blocks.first().copied() else { return Ok(refused(WinError::code::<8>())) };
        let held = perf.providers.get(&next.provider).ok_or(refusal(PerfCase::UnknownProvider))?;
        let counters = held.sets.get(&next.set).ok_or(refusal(PerfCase::UnknownProvider))?.len();
        let size = instance_size(Contents { counters, units: next.name.len() }).ok_or(refusal(PerfCase::LongName))?;
        let slots = u32::try_from(counters).map_err(|_| refusal(PerfCase::LongName))?.wrapping_mul(SLOT);
        let offset = HEADER.wrapping_add(slots);
        let name: Vec<u8> = next.name.iter().flat_map(|unit| unit.to_le_bytes()).chain([0, 0]).collect();
        let length = u32::try_from(name.len()).map_err(|_| refusal(PerfCase::LongName))?;
        let mut header = next.set.to_vec();
        for value in [size, next.id, offset, length] {
            header.extend_from_slice(&value.to_le_bytes());
        }
        guest.write(Va::new(block), &header)?;
        guest.write(Va::new(block.wrapping_add(offset)), &name)?;
        perf.instances.insert(block, Instance { owner: next.provider, set: next.set, name: next.name, id: next.id });
        Ok(Step::Done(Answer::new(block)))
    }
}

/// PerfDeleteInstance の続き。
#[derive(Clone, Copy, Debug, Save)]
pub struct Deleting;

/// PerfDeleteInstance(Provider, Instance)。
pub struct DeleteInstance;

impl Operation for DeleteInstance {
    type Args = (Handle, Va);
    type State<'a> = Providing<'a>;
    type Ask = Release;
    type Next = Deleting;

    fn start(state: Providing<'_>, (provider, instance): (Handle, Va)) -> Result<Step<Release, Deleting>, Halt> {
        if provider.0 == 0 || instance.get() == 0 {
            return Ok(Step::Done(Answer::new(INVALID)));
        }
        if !state.perf.providers.contains_key(&provider.0) {
            return Err(refusal(PerfCase::UnknownProvider));
        }
        state.perf.instances.remove(&instance.get()).ok_or(refusal(PerfCase::UnknownInstance))?;
        Ok(Step::Ask(Release { block: instance.get() }, Deleting))
    }

    fn resume(_: Providing<'_>, _: Deleting, released: bool) -> Result<Step<Release, Deleting>, Halt> {
        if released { Ok(Step::Done(Answer::new(0))) } else { Err(refusal(PerfCase::ForeignBlock)) }
    }
}

/// インスタンス `instance` のカウンター `id` の値の枠の番地。書き方 `want` を受け付けなければ、返す値。
fn slot(perf: &Perf, provider: Handle, instance: Va, id: u32, want: Kind) -> Result<Result<Va, u32>, Halt> {
    if provider.0 == 0 || instance.get() == 0 {
        return Ok(Err(INVALID));
    }
    if !perf.providers.contains_key(&provider.0) {
        return Err(refusal(PerfCase::UnknownProvider));
    }
    let held = perf.instances.get(&instance.get()).ok_or(refusal(PerfCase::UnknownInstance))?;
    let counters = perf.providers.get(&held.owner).and_then(|owner| owner.sets.get(&held.set)).ok_or(refusal(PerfCase::UnknownInstance))?;
    let mut offset = HEADER;
    for counter in counters {
        if counter.id == id {
            return Ok(if counter.kind == want { Ok(Va::new(instance.get().wrapping_add(offset))) } else { Err(INVALID) });
        }
        offset = offset.wrapping_add(SLOT);
    }
    Ok(Err(NOT_FOUND))
}

/// 値の枠に `bytes` を書く。
fn put(state: Providing<'_>, provider: Handle, instance: Va, id: u32, want: Kind, bytes: &[u8]) -> Result<Answer, Halt> {
    let Providing { perf, mut guest } = state;
    match slot(perf, provider, instance, id, want)? {
        Ok(at) => {
            guest.write(at, bytes)?;
            Ok(Answer::new(0))
        }
        Err(code) => Ok(Answer::new(code)),
    }
}

/// PerfSetCounterRefValue(Provider, Instance, CounterId, Address)。
///
/// # 契約
/// - 後: 参照のカウンターの枠に番地を書いて 0。ハンドルかインスタンスが NULL か他の形のカウンターなら ERROR_INVALID_PARAMETER、
///   無い番号は ERROR_NOT_FOUND @test(a_value_goes_only_into_its_own_form)
///
/// # Errors
/// 知らないハンドルかインスタンス、触れられないなら止まる。
pub fn set_counter_ref_value(state: Providing<'_>, (provider, instance, id, address): (Handle, Va, Number, Va)) -> Result<Answer, Halt> {
    put(state, provider, instance, id.0, Kind::Reference, &u64::from(address.get()).to_le_bytes())
}

/// PerfSetULongCounterValue(Provider, Instance, CounterId, Value)。
///
/// # 契約
/// - 後: 4 バイトのカウンターの枠に値を書いて 0。他は PerfSetCounterRefValue と同じ @test(a_value_goes_only_into_its_own_form)
///
/// # Errors
/// 知らないハンドルかインスタンス、触れられないなら止まる。
pub fn set_ulong_counter_value(state: Providing<'_>, (provider, instance, id, value): (Handle, Va, Number, Number)) -> Result<Answer, Halt> {
    put(state, provider, instance, id.0, Kind::Long, &value.0.to_le_bytes())
}

/// PerfSetULongLongCounterValue(Provider, Instance, CounterId, Value)。
///
/// # 契約
/// - 後: 8 バイトのカウンターの枠に値を書いて 0。他は PerfSetCounterRefValue と同じ @test(a_value_goes_only_into_its_own_form)
///
/// # Errors
/// 知らないハンドルかインスタンス、触れられないなら止まる。
pub fn set_ulong_long_counter_value(state: Providing<'_>, (provider, instance, id, value): (Handle, Va, Number, LargeInteger)) -> Result<Answer, Halt> {
    put(state, provider, instance, id.0, Kind::LongLong, &value.0.to_le_bytes())
}
