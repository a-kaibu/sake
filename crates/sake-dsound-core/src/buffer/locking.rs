//! バッファの中身を Lock し Unlock する方法。

use smallvec::SmallVec;
use sake_core::end::Broken;
use sake_save::Save;
use sake_winapi::args::{ComObject, DataLength, Flags, Offset};
use sake_winapi::guest::{Guest, Va};
use sake_winapi::portable::{Encoded, WordOut};
use sake_winapi::step::{Answer, Halt, Operation, Step};
use sake_winapi::error::WinError;

use super::playback::Playback;
use super::{Buffers, buffer, buffer_mut, coop_level, put, resolve};
use crate::access::primary_access;
use crate::cases::DsoundCase;
use crate::object::Kind;
use crate::result::{DS_OK, E_INVALIDARG};
use crate::{clock, lock};

/// 出力を進めた後で錠を取る。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct Locking {
    /// 呼んだオブジェクト。
    this: u32,
    /// 四つの出力先。
    targets: Targets,
    /// 錠の先頭の位置。
    start: u32,
    /// 一つめの長さ。
    first: u32,
    /// 二つめ (折り返した分) の長さ。
    second: u32,
    /// 錠の旗。
    flags: u32,
}

/// Lock の四つの出力先。二つの番地の出力先は番地の幅で書く。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
struct Targets {
    /// 一つめの部分の番地。
    p1: WordOut,
    /// 一つめの部分の長さ。
    b1: Va,
    /// 二つめの部分の番地。
    p2: WordOut,
    /// 二つめの部分の長さ。
    b2: Va,
}

impl Targets {
    /// 出力先の番地の四つ。
    fn places(self) -> [u32; 4] {
        [self.p1.at(), self.b1, self.p2.at(), self.b2].map(Va::get)
    }

    /// 値 `values` をそれぞれの幅で書くバイト。
    fn encoded(self, values: [u32; 4]) -> [Encoded; 4] {
        let [first, first_len, second, second_len] = values;
        [self.p1.encoded(first), Encoded::Narrow(first_len.to_le_bytes()), self.p2.encoded(second), Encoded::Narrow(second_len.to_le_bytes())]
    }
}

/// 0 を書いた出力先の後の、断る錠の答え。書き込み位置からの錠は、まだ一度も成功していなければ最後のエラーも変える。
const fn refuse_lock(cursor_locked: bool, mode: lock::Mode) -> Answer {
    if mode.from_cursor && !cursor_locked { Answer::fail(WinError::SXS_KEY_NOT_FOUND, E_INVALIDARG) } else { Answer::new(E_INVALIDARG) }
}

/// 一次バッファの Lock。範囲を見ずに四つの出力を 0 にする。
///
/// # Errors
///
/// NULL の出力先 (一次バッファでは測っていない)、測っていない協調レベル、手放した装置なら拒む。
fn lock_primary(view: &mut Buffers<'_>, device: u32, targets: Targets, flags: u32) -> Result<Answer, Halt> {
    if targets.places().contains(&0) {
        return Err(Halt::Refused(DsoundCase::LockPrimaryBuffer.into()));
    }
    let answer = match lock::mode(flags) {
        None => E_INVALIDARG,
        Some(_) => primary_access(coop_level(view.objects, device)?).ok_or(Halt::Refused(DsoundCase::LockPrimaryBuffer.into()))?.lock,
    };
    for (out, zero) in targets.places().into_iter().zip(targets.encoded([0; 4])) {
        put(&mut view.guest, Va::new(out), &zero)?;
    }
    Ok(Answer::new(answer))
}

/// `memory` を分け合う他のバッファ (複製元と複製先) が錠している範囲。
fn held_elsewhere(view: &Buffers<'_>, memory: Option<(u32, u32)>, this: u32) -> Vec<lock::Held> {
    let mut others = Vec::new();
    for (&address, object) in view.objects.iter() {
        if address != this {
            others.extend_from_slice(object.kind.held_on(memory));
        }
    }
    others
}

/// 出力を進めた後で、範囲を錠して番地と長さを書く。
fn take(mut view: Buffers<'_>, pending: Locking) -> Result<Step<Playback, Locking>, Halt> {
    let Locking { this, targets, start, first, second, flags } = pending;
    let mode = lock::mode(flags).ok_or(Halt::Broken(Broken::State("受けない旗の錠を進めた")))?;
    let memory = buffer(view.objects, this)?.memory;
    let (base, _len) = memory.ok_or(Halt::Broken(Broken::State("二次バッファのデータが無い")))?;
    // 折り返した二つは別々の錠: 二つめが重なって断られても、一つめは錠されたまま残る。
    for range in [lock::Held { at: start, len: first }, lock::Held { at: 0, len: second }] {
        if range.len == 0 {
            continue;
        }
        let others = held_elsewhere(&view, memory, this);
        let target = resolve(view.objects, this)?;
        let locked = buffer_mut(view.objects, target)?;
        if !locked.hold(&others, range) {
            return Ok(Step::Done(refuse_lock(*view.cursor_locked, mode)));
        }
    }
    if mode.from_cursor {
        *view.cursor_locked = true;
    }
    let second_base = if second == 0 { 0 } else { base };
    for (out, value) in targets.places().into_iter().zip(targets.encoded([clock::Memory(base).address(start), first, second_base, second])) {
        if out != 0 {
            put(&mut view.guest, Va::new(out), &value)?;
        }
    }
    Ok(Step::Done(Answer::new(DS_OK)))
}

/// `Lock` — 実機: 出力先と旗と範囲を確かめ、折り返すと二つに分ける (guest/dslock.golden、dsound.golden の lockw-b1=640・b2=1360)。
///
/// # 契約
/// - 拒む: バッファでないオブジェクト、書けない出力先、測っていない協調レベルの一次バッファ、一次バッファへの NULL の出力先 @test(prop_only_buffers_answer)
/// - 後: 一次バッファは範囲を見ずに四つの出力を 0 にして協調レベルの答え @test(prop_a_primary_lock_needs_write_access) @test(sake::guests dsprimary::the_default_host_matches_windows)。二次バッファは出力先の組の 0 を書き、出力先の組・旗・範囲の誤りと錠の重なりは E_INVALIDARG。DSBLOCK_FROMWRITECURSOR は書き込み位置から、DSBLOCK_ENTIREBUFFER は全体の長さ。他は、折り返すときは二つの部分の番地と長さを書いて DS_OK。二つめの出力先が NULL なら一つめの部分だけを書く @test(prop_a_lock_splits_at_the_end) @test(sake::dsound dsound::the_dsound_scenario_matches_windows) @test(sake::guests dslock::the_default_host_matches_windows)
pub struct Lock;

impl Operation for Lock {
    type Args = (ComObject, Offset, DataLength, WordOut, Va, WordOut, Va, Flags);
    type State<'a> = Buffers<'a>;
    type Ask = Playback;
    type Next = Locking;

    fn start(mut view: Buffers<'_>, (this, offset, bytes, p1, b1, p2, b2, flags): Self::Args) -> Result<Step<Playback, Locking>, Halt> {
        let locked = buffer(view.objects, this.0)?;
        let (size, primary, memory, cursor) = (locked.bytes.get(), locked.primary, locked.memory, locked.write_position(view.now));
        let targets = Targets { p1, b1, p2, b2 };
        if let Some(device) = primary {
            return lock_primary(&mut view, device, targets, flags.0).map(Step::Done);
        }
        let outs = lock::outs(targets.places().map(|out| out != 0));
        zero(&mut view.guest, targets, outs.zeroed)?;
        let Some(mode) = lock::mode(flags.0).filter(|_| outs.complete) else { return Ok(Step::Done(Answer::new(E_INVALIDARG))) };
        let start = if mode.from_cursor { cursor } else { offset.0 };
        let length = if mode.entire { size } else { bytes.0 };
        let Some((first, second)) = lock::split(size, lock::Held { at: start, len: length }) else { return Ok(Step::Done(refuse_lock(*view.cursor_locked, mode))) };
        let pending = Locking { this: this.0, targets, start, first, second, flags: flags.0 };
        // 複製元・複製先のどちらで書き換えても、既に消費した音は変えない。
        let playing: SmallVec<[u32; 2]> = view.objects.iter().filter_map(|(&address, object)| match &object.kind {
            Kind::Buffer(other) if other.memory == memory && other.output.is_some() => Some(address),
            Kind::Buffer(_) | Kind::Device(_) | Kind::DeviceUnknown { .. } | Kind::BufferUnknown { .. } | Kind::Notify { .. } | Kind::NotifyUnknown { .. } => None,
        }).collect();
        if playing.is_empty() { take(view, pending) } else { Ok(Step::Ask(Playback::Advance(playing), pending)) }
    }

    fn resume(view: Buffers<'_>, next: Locking, (): ()) -> Result<Step<Playback, Locking>, Halt> {
        take(view, next)
    }
}

/// `zeroed` の立つ出力先に 0 を書く。
fn zero(guest: &mut Guest<'_>, targets: Targets, zeroed: [bool; 4]) -> Result<(), Halt> {
    for ((out, bytes), zeroed) in targets.places().into_iter().zip(targets.encoded([0; 4])).zip(zeroed) {
        if zeroed {
            put(guest, Va::new(out), &bytes)?;
        }
    }
    Ok(())
}

/// `Unlock` — 指した先頭の錠を外す。長さは見ない。
///
/// # Errors
///
/// バッファでないオブジェクトと、測っていない組なら拒む。
///
/// # 契約
/// - 後: 一次バッファは DS_OK。二次バッファは指した錠を外して DS_OK、指す錠が無ければ E_INVALIDARG @test(prop_unlocking_frees_the_range) @test(sake::guests dsoundrandom::the_default_host_matches_windows)
pub fn unlock(view: Buffers<'_>, (this, p1, _b1, p2, _b2): (ComObject, Va, DataLength, Va, DataLength)) -> Result<Answer, Halt> {
    let unlocked = buffer(view.objects, this.0)?;
    if unlocked.primary.is_some() {
        return Ok(Answer::new(DS_OK));
    }
    let (base, _len) = unlocked.memory.ok_or(Halt::Broken(Broken::State("二次バッファのデータが無い")))?;
    let [first, second] = [p1, p2].map(|at| (at.get() != 0).then_some(clock::Memory(base).offset(at.get())));
    let target = resolve(view.objects, this.0)?;
    let buffer = buffer_mut(view.objects, target)?;
    match buffer.release(first, second) {
        lock::Release::Done => Ok(Answer::new(DS_OK)),
        lock::Release::Refused => Ok(Answer::new(E_INVALIDARG)),
        lock::Release::Unmeasured => Err(Halt::Refused(DsoundCase::UnmeasuredUnlock.into())),
    }
}
