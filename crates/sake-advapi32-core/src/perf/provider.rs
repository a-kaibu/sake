//! 提供側の開始と組の登録と終了。

use sake_save::Save;
use sake_winapi::alloc::Release;
use sake_winapi::args::{Handle, Number};
use sake_winapi::guest::{Guest, Ptr, Va};
use sake_winapi::portable::{CodeAt, HandleOut};
use sake_winapi::step::{Answer, Halt, Operation, Step};

use super::{Counter, Perf, Provider, SetId, kind_of, refusal};
use crate::cases::PerfCase;

/// ERROR_INVALID_PARAMETER。
const INVALID: u32 = 87;
/// ERROR_ALREADY_EXISTS。
const EXISTS: u32 = 183;
/// PERF_COUNTERSET_INFO の大きさ。
const SET_INFO: u32 = 40;
/// PERF_COUNTER_INFO の大きさ。
const COUNTER_INFO: u32 = 32;
/// 32 ビットと 64 ビットの PERF_PROVIDER_CONTEXT の大きさ。
const CONTEXT: [u32; 2] = [24, 40];

/// 性能カウンターの関数の借りる状態。
pub struct Providing<'a> {
    /// 性能カウンターの状態。
    pub perf: &'a mut Perf,
    /// 呼んだプログラムのメモリ。
    pub guest: Guest<'a>,
}

/// 提供側を一つ作ってハンドルを `out` に書く。
fn open(state: Providing<'_>, guid: Va, out: HandleOut) -> Result<Answer, Halt> {
    let Providing { perf, mut guest } = state;
    if guid.get() == 0 || out.at().get() == 0 {
        return Ok(Answer::new(INVALID));
    }
    guest.read::<16>(guid)?;
    let handle = perf.handle().ok_or(Halt::Exhausted(kome::Resource::Objects))?;
    guest.write(out.at(), &out.encoded(handle))?;
    perf.providers.insert(handle, Provider::default());
    Ok(Answer::new(0))
}

/// PerfStartProvider(ProviderGuid, ControlCallback, &Provider)。利用側は提供側を見つけないので、呼び戻しは呼ばない。
///
/// # 契約
/// - 後: GUID か書き戻し先が NULL なら ERROR_INVALID_PARAMETER、他は新しいハンドルを書いて 0 @test(a_provider_takes_a_guid_and_an_out)
///
/// # Errors
/// 触れられないか、ハンドルが尽きれば止まる。
pub fn start_provider(state: Providing<'_>, (guid, _, out): (Va, CodeAt, HandleOut)) -> Result<Answer, Halt> {
    open(state, guid, out)
}

/// PerfStartProviderEx(ProviderGuid, ProviderContext, &Provider)。
///
/// # 契約
/// - 後: ProviderContext が NULL でなく ContextSize が構造体より小さければ ERROR_INVALID_PARAMETER、他は PerfStartProvider と同じ
///   @test(a_short_context_is_refused)
///
/// # Errors
/// 触れられないか、ハンドルが尽きれば止まる。
pub fn start_provider_ex(mut state: Providing<'_>, (guid, context, out): (Va, Ptr, HandleOut)) -> Result<Answer, Halt> {
    let [narrow, wide] = CONTEXT;
    let needed = if out.is_narrow() { narrow } else { wide };
    let context = context.near().ok_or(refusal(PerfCase::FarContext))?;
    if context.get() != 0 && u32::from_le_bytes(state.guest.read(context)?) < needed {
        return Ok(Answer::new(INVALID));
    }
    open(state, guid, out)
}

/// `at` から `offset` バイト先。
const fn field(at: Va, offset: u32) -> Va {
    Va::new(at.get().wrapping_add(offset))
}

/// PerfSetCounterSetInfo(Provider, Template, TemplateSize)。
///
/// # 契約
/// - 後: ハンドルか雛形が NULL、大きさが見出しとカウンターの数に足りない、カウンターが無いなら ERROR_INVALID_PARAMETER。同じ組が
///   あれば ERROR_ALREADY_EXISTS。他は組を登録して 0 @test(a_counter_set_is_registered_once)
/// - 拒む: 知らないハンドル
///
/// # Errors
/// 触れられなければ [`Halt::Fault`]。
pub fn set_counter_set_info(state: Providing<'_>, (provider, template, size): (Handle, Va, Number)) -> Result<Answer, Halt> {
    let Providing { perf, mut guest } = state;
    if provider.0 == 0 || template.get() == 0 || size.0 < SET_INFO {
        return Ok(Answer::new(INVALID));
    }
    let provider = perf.providers.get_mut(&provider.0).ok_or(refusal(PerfCase::UnknownProvider))?;
    let set: SetId = guest.read(template)?;
    let count = u32::from_le_bytes(guest.read(field(template, 32))?);
    let needed = u64::from(count).saturating_mul(u64::from(COUNTER_INFO)).saturating_add(u64::from(SET_INFO));
    if count == 0 || u64::from(size.0) < needed {
        return Ok(Answer::new(INVALID));
    }
    if provider.sets.contains_key(&set) {
        return Ok(Answer::new(EXISTS));
    }
    let mut counters: Vec<Counter> = Vec::new();
    let mut at = field(template, SET_INFO);
    for _ in 0..count {
        let id = u32::from_le_bytes(guest.read(at)?);
        let ty = u32::from_le_bytes(guest.read(field(at, 4))?);
        let attributes = u64::from_le_bytes(guest.read(field(at, 8))?);
        counters.push(Counter { id, kind: kind_of(ty, attributes) });
        at = field(at, COUNTER_INFO);
    }
    provider.sets.insert(set, counters);
    Ok(Answer::new(0))
}

/// PerfStopProvider の続き。まだ返していない塊。
#[derive(Clone, Debug, Save)]
pub struct Stopping(Vec<u32>);

/// `blocks` を一つずつ返し、無くなれば 0。
fn release_next(mut blocks: Vec<u32>) -> Step<Release, Stopping> {
    if let Some(block) = blocks.pop() { Step::Ask(Release { block }, Stopping(blocks)) } else { Step::Done(Answer::new(0)) }
}

/// PerfStopProvider(Provider)。残っているインスタンスの塊も返す。
pub struct StopProvider;

impl Operation for StopProvider {
    type Args = (Handle,);
    type State<'a> = Providing<'a>;
    type Ask = Release;
    type Next = Stopping;

    fn start(state: Providing<'_>, (provider,): (Handle,)) -> Result<Step<Release, Stopping>, Halt> {
        if provider.0 == 0 {
            return Ok(Step::Done(Answer::new(INVALID)));
        }
        state.perf.providers.remove(&provider.0).ok_or(refusal(PerfCase::UnknownProvider))?;
        let mut blocks = Vec::new();
        for (block, instance) in &state.perf.instances {
            if instance.owner == provider.0 {
                blocks.push(*block);
            }
        }
        for block in &blocks {
            state.perf.instances.remove(block);
        }
        Ok(release_next(blocks))
    }

    fn resume(_: Providing<'_>, next: Stopping, released: bool) -> Result<Step<Release, Stopping>, Halt> {
        if released { Ok(release_next(next.0)) } else { Err(refusal(PerfCase::ForeignBlock)) }
    }
}
