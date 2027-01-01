//! 名前つきのカーネルオブジェクト (イベント・セマフォ・mutex・待機可能タイマ) を作る・開く・閉じる。
//!
//! Windows ではこれらと写像が一つの名前空間を共有する。ある種類の名前で別の種類を作ると、関数は NULL を返して最後のエラーは
//! ERROR_INVALID_HANDLE になり、別の種類の名前を開くのも同じ (guest/namedmutex.golden の `kind.*`)。名前は大文字と小文字を
//! 区別する。ハンドルは合図を一つずつ保持し、最後のハンドルが閉じると名前が消える。

use kome::SignalSpec;
use kome::{ObjectId, Resource, SignalMode};
use sake_core::end::Broken;
use sake_winapi::args::{AccessMask, Handle};
use sake_winapi::error::WinError;
use sake_winapi::guest::Guest;
use sake_winapi::step::{Answer, Halt};

use crate::codepage::CodePage;
use crate::handles::rights::{Kind, Rights};
use crate::handles::{Handles, MutexRef, Object, Signal};
use crate::sync::{Closed, MutexKey, ObjectName, Objects, Shared};

pub use name::{Name, NameAt, read_name};
pub use recipe::{Recipe, mode};

mod name;
mod recipe;
#[cfg(kani)]
mod proofs;
#[cfg(test)]
pub(crate) mod tests;

/// 作る・開く・閉じる関数の触る所。
pub trait Namespace {
    /// 呼んだプログラムのメモリ。
    fn guest(&mut self) -> Guest<'_>;

    /// 既定の ANSI コードページ。
    fn code_page(&self) -> CodePage;

    /// ハンドルの表。
    fn handles(&mut self) -> &mut Handles;

    /// 名前とハンドルの数の表。
    fn objects(&mut self) -> &mut Objects;

    /// 合図を作る。上限 `most` で `start` から。取れなければ `None`。
    ///
    /// # Errors
    /// kome の失敗。
    fn create_signal(&mut self, spec: SignalSpec) -> Result<Option<ObjectId>, Halt>;

    /// mutex を作る。`held` なら呼んだスレッドが持つ。取れなければ `None`。
    ///
    /// # Errors
    /// kome の失敗。
    fn make_mutex(&mut self, held: bool) -> Result<Option<MutexKey>, Halt>;

    /// 待機可能タイマを作る。`fine` なら期限を時計の割り込みに合わせない。取れなければ `None`。
    ///
    /// # Errors
    /// kome の失敗。
    fn make_timer(&mut self, mode: SignalMode, fine: bool) -> Result<Option<ObjectId>, Halt>;

    /// mutex の合図。
    ///
    /// # Errors
    /// その鍵の mutex が無い。
    fn mutex_signal(&mut self, key: MutexKey) -> Result<ObjectId, Halt>;

    /// 合図の保持を一つ足す。足せなければ偽。
    ///
    /// # Errors
    /// kome の失敗。
    fn retain(&mut self, signal: ObjectId) -> Result<bool, Halt>;

    /// 合図の保持を一つ放す。
    ///
    /// # Errors
    /// kome の失敗。
    fn release(&mut self, signal: ObjectId) -> Result<(), Halt>;

    /// 最後のハンドルが閉じた mutex かタイマの状態を捨てる。
    ///
    /// # Errors
    /// 待っている mutex を閉じるのは扱わない使い方。
    fn forget(&mut self, shared: Shared) -> Result<(), Halt>;
}

const fn kind_of(shared: Shared) -> Option<Kind> {
    match shared {
        Shared::Event(_) => Some(Kind::Event),
        Shared::Semaphore(_) => Some(Kind::Semaphore),
        Shared::Mutex(_) => Some(Kind::Mutex),
        Shared::Timer(_) => Some(Kind::Timer),
        Shared::Section(_) | Shared::Resource(_) => None,
    }
}

const NOT_WAITABLE: Halt = Halt::Broken(Broken::State("写像を待ち合わせのオブジェクトとして扱った"));

const fn state(reason: &'static str) -> Halt {
    Halt::Broken(Broken::State(reason))
}

/// 共有するオブジェクトの合図。
///
/// # Errors
/// 写像と、無い mutex。
pub fn signal(space: &mut dyn Namespace, shared: Shared) -> Result<ObjectId, Halt> {
    match shared {
        Shared::Event(object) | Shared::Semaphore(object) | Shared::Timer(object) => Ok(object),
        Shared::Mutex(key) => space.mutex_signal(key),
        Shared::Section(_) | Shared::Resource(_) => Err(NOT_WAITABLE),
    }
}

const fn pointing(shared: Shared, rights: Rights) -> Result<Object, Halt> {
    match shared {
        Shared::Event(object) => Ok(Object::Event(Signal { object, rights })),
        Shared::Semaphore(object) => Ok(Object::Semaphore(Signal { object, rights })),
        Shared::Timer(object) => Ok(Object::Timer(Signal { object, rights })),
        Shared::Mutex(key) => Ok(Object::Mutex(MutexRef { key, rights })),
        Shared::Section(_) | Shared::Resource(_) => Err(NOT_WAITABLE),
    }
}

/// 保持を足した合図を指すハンドルを足す。表に入らなければ保持を放して止まる。
fn held(space: &mut dyn Namespace, shared: Shared, rights: Rights) -> Result<Handle, Halt> {
    let object = pointing(shared, rights)?;
    let Some(handle) = space.handles().insert(object) else {
        let signal = signal(space, shared)?;
        space.release(signal)?;
        return Err(Halt::Exhausted(Resource::HostMemory));
    };
    Ok(handle)
}

/// もう一つのハンドル。合図の保持を足せなければ `None`。
///
/// # Errors
/// kome の失敗。
///
/// # 契約
/// - 後: 名前の表のハンドルの数を一つ足す @test(a_name_lives_until_its_last_handle)
pub fn another(space: &mut dyn Namespace, shared: Shared, rights: Rights) -> Result<Option<Handle>, Halt> {
    let signal = signal(space, shared)?;
    if !space.retain(signal)? {
        return Ok(None);
    }
    let handle = held(space, shared, rights)?;
    space.objects().opened(shared).map_err(state)?;
    Ok(Some(handle))
}

fn made(space: &mut dyn Namespace, recipe: Recipe) -> Result<Option<Shared>, Halt> {
    Ok(match recipe {
        Recipe::Event { mode, set } => space.create_signal(SignalSpec::new(mode, 1).starting_at(u64::from(set)))?.map(Shared::Event),
        Recipe::Semaphore { first, most } => space.create_signal(SignalSpec::new(SignalMode::Consume, u64::from(most)).starting_at(u64::from(first)))?.map(Shared::Semaphore),
        Recipe::Mutex { held } => space.make_mutex(held)?.map(Shared::Mutex),
        Recipe::Timer { mode, fine } => space.make_timer(mode, fine)?.map(Shared::Timer),
    })
}

/// 作る関数の引数。
#[derive(Clone, Copy, Debug)]
pub struct Creation {
    /// 名前の引数。
    pub name: NameAt,
    /// 作るもの。
    pub recipe: Recipe,
    /// 求める権利。
    pub asked: AccessMask,
    /// 子のプロセスが受け継ぐか。
    pub inherited: bool,
}

/// `CreateEvent`・`CreateSemaphore`・`CreateMutex`・`CreateWaitableTimer` の組。
///
/// # Errors
/// 読めない名前は扱わない使い方。
///
/// # 契約
/// - 後: 同じ名前があれば同じ種類のもう一つのハンドルと `ERROR_ALREADY_EXISTS`、無ければ作って `ERROR_SUCCESS`。違う種類は NULL @test(a_name_lives_until_its_last_handle) @test(sake::guests namedmutex::the_default_host_matches_windows)
pub fn create(space: &mut dyn Namespace, Creation { name, recipe, asked, inherited }: Creation) -> Result<Answer, Halt> {
    let code_page = space.code_page();
    let name = read_name(space.guest(), name, code_page)?;
    let name = match recipe.makeable().and_then(|()| Rights::auditable(asked, name.given())).and_then(|()| name.into_creation()) {
        Ok(name) => name,
        Err(error) => return Ok(Answer::fail(error, 0)),
    };
    let existing = name.as_ref().and_then(|name| space.objects().find(name));
    let (handle, error) = if let Some(shared) = existing {
        let rights = match Rights::opened(recipe.kind(), kind_of(shared), asked) {
            Ok(rights) => rights,
            Err(error) => return Ok(Answer::fail(error, 0)),
        };
        (another(space, shared, rights)?, WinError::ALREADY_EXISTS)
    } else {
        (first(space, recipe, asked, name)?, WinError::SUCCESS)
    };
    let Some(handle) = handle else { return Ok(Answer::fail(WinError::NO_SYSTEM_RESOURCES, 0)) };
    space.handles().set_inherited(handle, inherited);
    Ok(Answer::fail(error, handle.0))
}

/// 名前を持つ (無いかもしれない) 新しいオブジェクトの最初のハンドル。
fn first(space: &mut dyn Namespace, recipe: Recipe, asked: AccessMask, name: Option<ObjectName>) -> Result<Option<Handle>, Halt> {
    let Some(shared) = made(space, recipe)? else { return Ok(None) };
    let handle = held(space, shared, Rights::created(recipe.kind(), asked))?;
    space.objects().insert(shared, name).map_err(state)?;
    Ok(Some(handle))
}

/// 開く関数の引数。
#[derive(Clone, Copy, Debug)]
pub struct Opening {
    /// 名前の引数。
    pub name: NameAt,
    /// 開く種類。
    pub kind: Kind,
    /// 求める権利。
    pub asked: AccessMask,
    /// 子のプロセスが受け継ぐか。
    pub inherited: bool,
}

/// `OpenEvent`・`OpenSemaphore`・`OpenMutex`・`OpenWaitableTimer` の組。
///
/// # Errors
/// 読めない名前は扱わない使い方。
///
/// # 契約
/// - 後: 名前のオブジェクトのもう一つのハンドル。無ければ `ERROR_FILE_NOT_FOUND`、違う種類は NULL @test(a_name_lives_until_its_last_handle)
pub fn open(space: &mut dyn Namespace, Opening { name, kind, asked, inherited }: Opening) -> Result<Answer, Halt> {
    let code_page = space.code_page();
    let name = match read_name(space.guest(), name, code_page)?.into_opening() {
        Ok(name) => name,
        Err(error) => return Ok(Answer::fail(error, 0)),
    };
    let Some(shared) = space.objects().find(&name) else { return Ok(Answer::fail(WinError::FILE_NOT_FOUND, 0)) };
    let rights = match Rights::opened(kind, kind_of(shared), asked) {
        Ok(rights) => rights,
        Err(error) => return Ok(Answer::fail(error, 0)),
    };
    let Some(handle) = another(space, shared, rights)? else { return Ok(Answer::fail(WinError::NO_SYSTEM_RESOURCES, 0)) };
    space.handles().set_inherited(handle, inherited);
    Ok(Answer::new(handle.0))
}

/// 閉じたハンドルの指していたオブジェクトの数を減らし、最後なら状態を捨てる。
///
/// # Errors
/// 待っている mutex の最後のハンドルは扱わない使い方。
///
/// # 契約
/// - 後: 合図の保持を一つ放す。最後のハンドルなら名前が消える @test(a_name_lives_until_its_last_handle)
pub fn close(space: &mut dyn Namespace, shared: Shared) -> Result<(), Halt> {
    // 共有の資源は合図を持たず、数だけを減らす。
    if let Shared::Resource(_) = shared {
        let _last = space.objects().closed(shared).map_err(state)?;
        return Ok(());
    }
    let signal = signal(space, shared)?;
    if space.objects().closed(shared).map_err(state)? == Closed::Last {
        space.forget(shared)?;
    }
    // 合図はハンドルごとに保持したので、閉じたハンドルの分を放す。
    space.release(signal)
}
