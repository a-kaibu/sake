//! 名前付きの同期オブジェクト (イベント・セマフォ・mutex・待機可能タイマ) を作る関数と開く関数。
//!
//! 作り方と名前の決まりは [`super::named`] が持つ。ここは各関数の引数の形を読んで渡す。

#[cfg(kani)]
mod proofs;
#[cfg(test)]
mod tests;

use sake_winapi::args::{AccessMask, Ansi, Bool32, Flags, Number, TextIn, Wide};
use sake_winapi::error::WinError;
use sake_winapi::guest::Va;
use sake_winapi::portable::{SecurityIn};
use sake_winapi::security::inherits;
use sake_winapi::step::{Answer, Halt};

use super::named::{self, Creation, NameAt, Namespace, Opening, Recipe, mode};
use crate::handles::rights::Kind;
use crate::wait::timer::TimerFlags;

/// 全ての権利を求めて作る。
fn create_whole(space: &mut dyn Namespace, security: SecurityIn, name: NameAt, recipe: Recipe) -> Result<Answer, Halt> {
    create(space, security, name, recipe, AccessMask(recipe.kind().all()))
}

/// 属性の継承の印で `recipe` を作る。
fn create(space: &mut dyn Namespace, security: SecurityIn, name: NameAt, recipe: Recipe, asked: AccessMask) -> Result<Answer, Halt> {
    let inherited = inherits(space.guest(), security)?;
    named::create(space, Creation { name, recipe, asked, inherited })
}

/// 旗の無い (`None`) 作り方は ERROR_INVALID_PARAMETER。
fn flagged(space: &mut dyn Namespace, security: SecurityIn, name: NameAt, recipe: Option<Recipe>, asked: AccessMask) -> Result<Answer, Halt> {
    match recipe {
        Some(recipe) => create(space, security, name, recipe, asked),
        None => Ok(Answer::fail(WinError::INVALID_PARAMETER, 0)),
    }
}

/// 名前で開く。
fn open(space: &mut dyn Namespace, kind: Kind, name: NameAt, (asked, inherit): (AccessMask, Bool32)) -> Result<Answer, Halt> {
    named::open(space, Opening { name, kind, asked, inherited: inherit.0 != 0 })
}

/// `CreateEventEx` の旗の作り方。
const fn event_flags(flags: u32) -> Option<Recipe> {
    if flags & !3 != 0 { None } else { Some(Recipe::Event { mode: mode(flags & 1 != 0), set: flags & 2 != 0 }) }
}

/// `CreateMutexEx` の旗の作り方。
const fn mutex_flags(flags: u32) -> Option<Recipe> {
    if flags & !1 != 0 { None } else { Some(Recipe::Mutex { held: flags != 0 }) }
}

/// `CreateSemaphoreEx` の旗 (0 だけ) の作り方。
const fn semaphore_flags(flags: u32, first: u32, most: u32) -> Option<Recipe> {
    if flags != 0 { None } else { Some(Recipe::Semaphore { first, most }) }
}

/// `CreateWaitableTimerEx` の旗の作り方。
const fn timer_flags(flags: u32) -> Option<Recipe> {
    match TimerFlags::of(flags) {
        None => None,
        Some(TimerFlags { manual, fine }) => Some(Recipe::Timer { mode: mode(manual), fine }),
    }
}

/// `CreateEventA`。
///
/// # Errors
/// 読めない名前とセキュリティ属性。
pub fn create_event_a(space: &mut dyn Namespace, (security, manual, initial, name): (SecurityIn, Bool32, Bool32, TextIn<Ansi>)) -> Result<Answer, Halt> {
    create_whole(space, security, NameAt::Ansi(name.va()), Recipe::Event { mode: mode(manual.0 != 0), set: initial.0 != 0 })
}

/// `CreateEventExA`。
///
/// # Errors
/// 読めない名前とセキュリティ属性。
pub fn create_event_ex_a(space: &mut dyn Namespace, (security, name, flags, access): (SecurityIn, TextIn<Ansi>, Flags, AccessMask)) -> Result<Answer, Halt> {
    flagged(space, security, NameAt::Ansi(name.va()), event_flags(flags.0), access)
}

/// `OpenEventA`。
///
/// # Errors
/// 読めない名前とセキュリティ属性。
pub fn open_event_a(space: &mut dyn Namespace, (access, inherit, name): (AccessMask, Bool32, TextIn<Ansi>)) -> Result<Answer, Halt> {
    open(space, Kind::Event, NameAt::Ansi(name.va()), (access, inherit))
}

/// `CreateMutexA`。
///
/// # Errors
/// 読めない名前とセキュリティ属性。
pub fn create_mutex_a(space: &mut dyn Namespace, (security, owned, name): (SecurityIn, Bool32, TextIn<Ansi>)) -> Result<Answer, Halt> {
    create_whole(space, security, NameAt::Ansi(name.va()), Recipe::Mutex { held: owned.0 != 0 })
}

/// `CreateMutexExA`。
///
/// # Errors
/// 読めない名前とセキュリティ属性。
pub fn create_mutex_ex_a(space: &mut dyn Namespace, (security, name, flags, access): (SecurityIn, TextIn<Ansi>, Flags, AccessMask)) -> Result<Answer, Halt> {
    flagged(space, security, NameAt::Ansi(name.va()), mutex_flags(flags.0), access)
}

/// `OpenMutexA`。
///
/// # Errors
/// 読めない名前とセキュリティ属性。
pub fn open_mutex_a(space: &mut dyn Namespace, (access, inherit, name): (AccessMask, Bool32, TextIn<Ansi>)) -> Result<Answer, Halt> {
    open(space, Kind::Mutex, NameAt::Ansi(name.va()), (access, inherit))
}

/// `CreateEventW`。
///
/// # Errors
/// 読めない名前とセキュリティ属性。
pub fn create_event_w(space: &mut dyn Namespace, (security, manual, initial, name): (SecurityIn, Bool32, Bool32, TextIn<Wide>)) -> Result<Answer, Halt> {
    create_whole(space, security, NameAt::Wide(name.va()), Recipe::Event { mode: mode(manual.0 != 0), set: initial.0 != 0 })
}

/// `WSACreateEvent`: 名前の無い、手で下ろすまで立ったままの、下りたイベント。
///
/// # Errors
/// [`named::create`] の失敗。
pub fn create_network_event(space: &mut dyn Namespace, (): ()) -> Result<Answer, Halt> {
    create_whole(space, SecurityIn::narrow(Va::new(0)), NameAt::Wide(Va::new(0)), Recipe::Event { mode: mode(true), set: false })
}

/// `CreateEventExW`。
///
/// # Errors
/// 読めない名前とセキュリティ属性。
pub fn create_event_ex_w(space: &mut dyn Namespace, (security, name, flags, access): (SecurityIn, TextIn<Wide>, Flags, AccessMask)) -> Result<Answer, Halt> {
    flagged(space, security, NameAt::Wide(name.va()), event_flags(flags.0), access)
}

/// `OpenEventW`。
///
/// # Errors
/// 読めない名前とセキュリティ属性。
pub fn open_event_w(space: &mut dyn Namespace, (access, inherit, name): (AccessMask, Bool32, TextIn<Wide>)) -> Result<Answer, Halt> {
    open(space, Kind::Event, NameAt::Wide(name.va()), (access, inherit))
}

/// `CreateMutexW`。
///
/// # Errors
/// 読めない名前とセキュリティ属性。
pub fn create_mutex_w(space: &mut dyn Namespace, (security, owned, name): (SecurityIn, Bool32, TextIn<Wide>)) -> Result<Answer, Halt> {
    create_whole(space, security, NameAt::Wide(name.va()), Recipe::Mutex { held: owned.0 != 0 })
}

/// `CreateMutexExW`。
///
/// # Errors
/// 読めない名前とセキュリティ属性。
pub fn create_mutex_ex_w(space: &mut dyn Namespace, (security, name, flags, access): (SecurityIn, TextIn<Wide>, Flags, AccessMask)) -> Result<Answer, Halt> {
    flagged(space, security, NameAt::Wide(name.va()), mutex_flags(flags.0), access)
}

/// `OpenMutexW`。
///
/// # Errors
/// 読めない名前とセキュリティ属性。
pub fn open_mutex_w(space: &mut dyn Namespace, (access, inherit, name): (AccessMask, Bool32, TextIn<Wide>)) -> Result<Answer, Halt> {
    open(space, Kind::Mutex, NameAt::Wide(name.va()), (access, inherit))
}

/// `CreateSemaphoreA`。
///
/// # Errors
/// 読めない名前とセキュリティ属性。
pub fn create_semaphore_a(space: &mut dyn Namespace, (security, first, most, name): (SecurityIn, Number, Number, TextIn<Ansi>)) -> Result<Answer, Halt> {
    create_whole(space, security, NameAt::Ansi(name.va()), Recipe::Semaphore { first: first.0, most: most.0 })
}

/// `CreateSemaphoreExA`。
///
/// # Errors
/// 読めない名前とセキュリティ属性。
pub fn create_semaphore_ex_a(space: &mut dyn Namespace, (security, first, most, name, flags, access): (SecurityIn, Number, Number, TextIn<Ansi>, Flags, AccessMask)) -> Result<Answer, Halt> {
    flagged(space, security, NameAt::Ansi(name.va()), semaphore_flags(flags.0, first.0, most.0), access)
}

/// `OpenSemaphoreA`。
///
/// # Errors
/// 読めない名前とセキュリティ属性。
pub fn open_semaphore_a(space: &mut dyn Namespace, (access, inherit, name): (AccessMask, Bool32, TextIn<Ansi>)) -> Result<Answer, Halt> {
    open(space, Kind::Semaphore, NameAt::Ansi(name.va()), (access, inherit))
}

/// `CreateWaitableTimerA`。
///
/// # Errors
/// 読めない名前とセキュリティ属性。
pub fn create_waitable_timer_a(space: &mut dyn Namespace, (security, manual, name): (SecurityIn, Bool32, TextIn<Ansi>)) -> Result<Answer, Halt> {
    create_whole(space, security, NameAt::Ansi(name.va()), Recipe::Timer { mode: mode(manual.0 != 0), fine: false })
}

/// `CreateWaitableTimerExA`。
///
/// # Errors
/// 読めない名前とセキュリティ属性。
pub fn create_waitable_timer_ex_a(space: &mut dyn Namespace, (security, name, flags, access): (SecurityIn, TextIn<Ansi>, Flags, AccessMask)) -> Result<Answer, Halt> {
    flagged(space, security, NameAt::Ansi(name.va()), timer_flags(flags.0), access)
}

/// `OpenWaitableTimerA`。
///
/// # Errors
/// 読めない名前とセキュリティ属性。
pub fn open_waitable_timer_a(space: &mut dyn Namespace, (access, inherit, name): (AccessMask, Bool32, TextIn<Ansi>)) -> Result<Answer, Halt> {
    open(space, Kind::Timer, NameAt::Ansi(name.va()), (access, inherit))
}

/// `CreateSemaphoreW`。
///
/// # Errors
/// 読めない名前とセキュリティ属性。
pub fn create_semaphore_w(space: &mut dyn Namespace, (security, first, most, name): (SecurityIn, Number, Number, TextIn<Wide>)) -> Result<Answer, Halt> {
    create_whole(space, security, NameAt::Wide(name.va()), Recipe::Semaphore { first: first.0, most: most.0 })
}

/// `CreateSemaphoreExW`。
///
/// # Errors
/// 読めない名前とセキュリティ属性。
pub fn create_semaphore_ex_w(space: &mut dyn Namespace, (security, first, most, name, flags, access): (SecurityIn, Number, Number, TextIn<Wide>, Flags, AccessMask)) -> Result<Answer, Halt> {
    flagged(space, security, NameAt::Wide(name.va()), semaphore_flags(flags.0, first.0, most.0), access)
}

/// `OpenSemaphoreW`。
///
/// # Errors
/// 読めない名前とセキュリティ属性。
pub fn open_semaphore_w(space: &mut dyn Namespace, (access, inherit, name): (AccessMask, Bool32, TextIn<Wide>)) -> Result<Answer, Halt> {
    open(space, Kind::Semaphore, NameAt::Wide(name.va()), (access, inherit))
}

/// `CreateWaitableTimerW`。
///
/// # Errors
/// 読めない名前とセキュリティ属性。
pub fn create_waitable_timer_w(space: &mut dyn Namespace, (security, manual, name): (SecurityIn, Bool32, TextIn<Wide>)) -> Result<Answer, Halt> {
    create_whole(space, security, NameAt::Wide(name.va()), Recipe::Timer { mode: mode(manual.0 != 0), fine: false })
}

/// `CreateWaitableTimerExW`。
///
/// # Errors
/// 読めない名前とセキュリティ属性。
pub fn create_waitable_timer_ex_w(space: &mut dyn Namespace, (security, name, flags, access): (SecurityIn, TextIn<Wide>, Flags, AccessMask)) -> Result<Answer, Halt> {
    flagged(space, security, NameAt::Wide(name.va()), timer_flags(flags.0), access)
}

/// `OpenWaitableTimerW`。
///
/// # Errors
/// 読めない名前とセキュリティ属性。
pub fn open_waitable_timer_w(space: &mut dyn Namespace, (access, inherit, name): (AccessMask, Bool32, TextIn<Wide>)) -> Result<Answer, Halt> {
    open(space, Kind::Timer, NameAt::Wide(name.va()), (access, inherit))
}
