//! 待ち合わせのオブジェクト (イベント・セマフォ・mutex・待機可能タイマ) を、名前と権利で作る・開く・閉じる。
//!
//! 種類ごとの関数 (A 版・W 版・Ex 版) は引数を [`Recipe`] と権利にするだけで、名前空間・権利・ハンドルの数の規則はここに一度だけ書く
//! (guest/syncex.golden)。確かめる順は、セマフォの数、名前の誤り、無い名前、監査の権利、種類の違い、他の権利である。

use kome::{ObjectId, Resource, SignalMode, SignalSpec};

use crate::end::{End, or_limit};
use crate::win::Reply;
use crate::win::ctx::Ctx;
use crate::win::error::WinError;
use crate::win::handles::{Handle, MutexRef, Object, Signal};
use crate::win::kernel32::Kernel32;
use crate::win::kernel32::folders::Chars;
use crate::win::kernel32::cycles::Grid;
use crate::win::kernel32::objects::{self, Closed, Shared};
use crate::win::kernel32::rights::{Kind, Rights};
use crate::win::kernel32::{mutex, semaphore, waitable};

/// 新しく作るオブジェクトの種類と初めの状態。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Recipe {
    /// イベント。
    Event {
        /// 待ちで印が下りるか。
        mode: SignalMode,
        /// 初めから印が立っているか。
        set: bool,
    },
    /// セマフォ。
    Semaphore {
        /// 始めの数。
        first: u32,
        /// 最大の数。
        most: u32,
    },
    /// mutex。
    Mutex {
        /// 作ったスレッドが初めから持つか。
        held: bool,
    },
    /// 待機可能タイマ。
    Timer {
        /// 待ちで印が下りるか。
        mode: SignalMode,
        /// 期限を合わせる時計。
        grid: Grid,
    },
}

impl Recipe {
    /// 作るものの種類。
    ///
    /// # 契約
    /// - 後: 種類 @test(sake::guests syncex::the_default_host_matches_windows)
    pub(super) const fn kind(self) -> Kind {
        match self {
            Recipe::Event { .. } => Kind::Event,
            Recipe::Semaphore { .. } => Kind::Semaphore,
            Recipe::Mutex { .. } => Kind::Mutex,
            Recipe::Timer { .. } => Kind::Timer,
        }
    }

    /// 初めの状態が作れるものか。
    ///
    /// # 契約
    /// - 拒む: 作れない数のセマフォは ERROR_INVALID_PARAMETER
    /// - 後: 作れれば `()` @kani(semaphore_counts) @test(sake::guests syncex::the_default_host_matches_windows)
    const fn makeable(self) -> Result<(), WinError> {
        match self {
            Recipe::Semaphore { first, most } => {
                if semaphore::countable(first, most) { Ok(()) } else { Err(WinError::INVALID_PARAMETER) }
            }
            Recipe::Event { .. } | Recipe::Mutex { .. } | Recipe::Timer { .. } => Ok(()),
        }
    }
}

/// 手動の指定 `manual` (0 でなければ手動) の合図の種類。
///
/// # 契約
/// - 後: `manual` が 0 でなければ `Keep` (待ちで減らない)、0 なら `Consume` @kani(waitable_signal_mode) @test(sake::guests waittimer::the_default_host_matches_windows)
///
/// 篩型で絞らない: BOOL はどの値でも (0 か、そうでないかだけを見る)
#[flux_rs::sig(fn(u32) -> SignalMode)]
pub(super) const fn mode(manual: u32) -> SignalMode {
    if manual != 0 { SignalMode::Keep } else { SignalMode::Consume }
}

/// 名前空間の項目 `shared` の、待ち合わせの種類。
///
/// # 契約
/// - 拒む: 写像なら None
/// - 後: 写像でなければその種類 @test(sake::guests syncex::the_default_host_matches_windows)
const fn kind_of(shared: Shared) -> Option<Kind> {
    match shared {
        Shared::Event(_) => Some(Kind::Event),
        Shared::Semaphore(_) => Some(Kind::Semaphore),
        Shared::Mutex(_) => Some(Kind::Mutex),
        Shared::Timer(_) => Some(Kind::Timer),
        Shared::Section(_) => None,
    }
}

/// `shared` を待つ合図。
///
/// # 契約
/// - 拒む: 写像か、状態の無い mutex は `state` の失敗
/// - 後: イベント・セマフォ・タイマはその合図、mutex は持ち主が無いときだけ立つ合図 @test(sake::guests syncex::the_default_host_matches_windows)
fn signal(kernel32: &Kernel32, shared: Shared) -> Result<ObjectId, End> {
    match shared {
        Shared::Event(object) | Shared::Semaphore(object) | Shared::Timer(object) => Ok(object),
        Shared::Mutex(key) => mutex::signal_of(kernel32, key),
        Shared::Section(_) => Err(crate::win::state("写像を待ち合わせのオブジェクトとして扱った")),
    }
}

/// `shared` を権利 `rights` で指すハンドルの中身。
///
/// # 契約
/// - 拒む: 写像は `state` の失敗
/// - 後: 種類のハンドルの中身 @test(sake::guests syncex::the_default_host_matches_windows)
const fn pointing(shared: Shared, rights: Rights) -> Result<Object, End> {
    match shared {
        Shared::Event(object) => Ok(Object::Event(Signal { object, rights })),
        Shared::Semaphore(object) => Ok(Object::Semaphore(Signal { object, rights })),
        Shared::Timer(object) => Ok(Object::Timer(Signal { object, rights })),
        Shared::Mutex(key) => Ok(Object::Mutex(MutexRef { key, rights })),
        Shared::Section(_) => Err(crate::win::state("写像を待ち合わせのオブジェクトとして扱った")),
    }
}

/// 保持した `shared` の、権利 `rights` のハンドルを表に入れる。
///
/// # 契約
/// - 前: `shared` の合図はこのハンドルの分を保持している @caller
/// - 拒む: ハンドルが尽きれば保持を放してから `Limit`
/// - 後: 新しいハンドル @test(sake::guests semname::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 保持を放してから止まる
fn held(ctx: &mut Ctx<'_, '_, Kernel32>, shared: Shared, rights: Rights) -> Result<Handle, End> {
    let object = pointing(shared, rights)?;
    let Some(handle) = ctx.parts().1.handles.insert(object) else {
        let (process, signal) = (ctx.process(), signal(ctx.dll(), shared)?);
        ctx.env().kernel.release_object(process, signal)?;
        return Err(End::Limit(Resource::HostMemory));
    };
    Ok(handle)
}

/// 名前空間に登録した `shared` の、権利 `rights` の新しいハンドルを作る (同じ名前で作るか開くとき、ハンドルを写すとき)。
///
/// # 契約
/// - 前: `shared` は名前空間に登録してある @caller
/// - 拒む: ハンドルが尽きれば (保持を放してから) `Limit`、登録が無ければ `state` の失敗
/// - 後: 合図をもう一つ保持して新しいハンドルを返し、名前空間のハンドルの数を一つ増やす。kome の資源が尽きて保持できなければ None (何も変えない) @test(sake::guests namedmutex::the_default_host_matches_windows) @test(sake::guests semname::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — ハンドルが尽きれば保持を放してから止まる
pub(super) fn another(ctx: &mut Ctx<'_, '_, Kernel32>, shared: Shared, rights: Rights) -> Result<Option<Handle>, End> {
    let (process, signal) = (ctx.process(), signal(ctx.dll(), shared)?);
    if or_limit(ctx.env().kernel.retain_object(process, signal))?.is_err() {
        return Ok(None);
    }
    let handle = held(ctx, shared, rights)?;
    ctx.dll_mut().objects.opened(shared)?;
    Ok(Some(handle))
}

/// `recipe` のオブジェクトを作り、このプロセスの分を一つ保持する。
///
/// # 契約
/// - 拒む: 鍵が尽きれば `Limit`
/// - 後: 初めの状態のオブジェクト。kome の資源が尽きれば None (作りかけは放す) @test(sake::guests syncex::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 作ったものを放してから止まる
fn made(ctx: &mut Ctx<'_, '_, Kernel32>, recipe: Recipe) -> Result<Option<Shared>, End> {
    let process = ctx.process();
    let (spec, wrap): (SignalSpec, fn(ObjectId) -> Shared) = match recipe {
        Recipe::Event { mode, set } => (SignalSpec::new(mode, 1).starting_at(u64::from(set)), Shared::Event),
        Recipe::Semaphore { first, most } => (SignalSpec::new(SignalMode::Consume, u64::from(most)).starting_at(u64::from(first)), Shared::Semaphore),
        Recipe::Mutex { held } => return Ok(mutex::make(ctx, held)?.map(Shared::Mutex)),
        Recipe::Timer { mode, grid } => return Ok(waitable::make(ctx, mode, grid)?.map(Shared::Timer)),
    };
    Ok(or_limit(ctx.env().kernel.create_object(process, spec))?.ok().map(wrap))
}

/// 名前 `name` の `recipe` のオブジェクトを権利 `asked` で作るか、同じ名前のものを開く (`Create*` の関数)。
///
/// # 契約
/// - 拒む: 読めない名前と属性、NULL でない記述子は `api` の `Unsupported`。ハンドルが尽きれば `Limit`
/// - 後: 作れない数のセマフォは ERROR_INVALID_PARAMETER、作れない名前はその最後のエラーで NULL。同じ名前のものがあれば、種類と権利 ([`Rights::opened`]) を確かめた新しいハンドルで最後のエラーは ERROR_ALREADY_EXISTS (初めの状態は見ない)、確かめて断ればその最後のエラーで NULL。無ければ、名前のあるものへの監査の権利 ([`Rights::created`]) を断り、`recipe` のものを作って最後のエラーは 0。NULL と空の名前は名前の無いもの。属性の継承の印をハンドルに付ける @test(sake::guests syncex::the_default_host_matches_windows) @test(sake::guests namedmutex::the_default_host_matches_windows) @test(sake::guests semname::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — kome の資源が尽きれば ERROR_NO_SYSTEM_RESOURCES と NULL
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, &str, (u32, (u32, Chars)), Recipe, u32) -> Result<Reply, End>)]
pub(super) fn create(ctx: &mut Ctx<'_, '_, Kernel32>, api: &'static str, (security, name): (u32, (u32, Chars)), recipe: Recipe, asked: u32) -> Result<Reply, End> {
    let process = ctx.process();
    let inherited = security != 0 && crate::win::security::attributes(process, ctx.env(), api, security)?;
    let name = objects::read(ctx, api, name)?;
    let name = match recipe.makeable().and_then(|()| name.into_creation()) {
        Ok(name) => name,
        Err(error) => return ctx.fail(error, 0),
    };
    let existing = name.as_ref().and_then(|name| ctx.dll().objects.find(name));
    let (handle, error) = if let Some(shared) = existing {
        let rights = match Rights::opened(recipe.kind(), kind_of(shared), asked) {
            Ok(rights) => rights,
            Err(error) => return ctx.fail(error, 0),
        };
        (another(ctx, shared, rights)?, WinError::ALREADY_EXISTS)
    } else {
        let rights = match Rights::created(recipe.kind(), asked, name.is_some()) {
            Ok(rights) => rights,
            Err(error) => return ctx.fail(error, 0),
        };
        let handle = match made(ctx, recipe)? {
            Some(shared) => {
                let handle = held(ctx, shared, rights)?;
                ctx.dll_mut().objects.insert(shared, name)?;
                Some(handle)
            }
            None => None,
        };
        (handle, WinError::SUCCESS)
    };
    let Some(handle) = handle else { return ctx.fail(WinError::NO_SYSTEM_RESOURCES, 0) };
    ctx.parts().1.handles.set_inherited(handle, inherited);
    ctx.set_last_error(error)?;
    Ok(Reply::Return(handle.0))
}

/// 全ての権利で作る ([`create`]。権利の引数の無い関数)。
///
/// # 契約
/// - 拒む: [`create`] の拒むもの
/// - 後: 種類の全ての権利を求めた [`create`] の答え @test(sake::guests syncex::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — [`create`] の失敗
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, &str, (u32, (u32, Chars)), Recipe) -> Result<Reply, End>)]
pub(super) fn create_whole(ctx: &mut Ctx<'_, '_, Kernel32>, api: &'static str, place: (u32, (u32, Chars)), recipe: Recipe) -> Result<Reply, End> {
    create(ctx, api, place, recipe, recipe.kind().all())
}

/// 名前 `name` の種類 `kind` のオブジェクトを、権利 `asked` で開く (`Open*` の関数)。
///
/// # 契約
/// - 拒む: 読めない名前は `api` の `Unsupported`。ハンドルが尽きれば `Limit`
/// - 後: 開けない名前 ([`objects::Name::into_opening`]) はその最後のエラー、無い名前は ERROR_FILE_NOT_FOUND、種類と権利の誤りは [`Rights::opened`] の最後のエラーで NULL。他は新しいハンドル (`inherit` が 0 でなければ継承の印を付ける) で、最後のエラーは変えない @test(sake::guests syncex::the_default_host_matches_windows) @test(sake::guests childproc::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — kome の資源が尽きれば ERROR_NO_SYSTEM_RESOURCES と NULL
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, &str, Kind, (u32, u32, u32), Chars) -> Result<Reply, End>)]
pub(super) fn open(ctx: &mut Ctx<'_, '_, Kernel32>, api: &'static str, kind: Kind, (asked, inherit, name): (u32, u32, u32), chars: Chars) -> Result<Reply, End> {
    let name = match objects::read(ctx, api, (name, chars))?.into_opening() {
        Ok(name) => name,
        Err(error) => return ctx.fail(error, 0),
    };
    let Some(shared) = ctx.dll().objects.find(&name) else { return ctx.fail(WinError::FILE_NOT_FOUND, 0) };
    let rights = match Rights::opened(kind, kind_of(shared), asked) {
        Ok(rights) => rights,
        Err(error) => return ctx.fail(error, 0),
    };
    let Some(handle) = another(ctx, shared, rights)? else { return ctx.fail(WinError::NO_SYSTEM_RESOURCES, 0) };
    ctx.parts().1.handles.set_inherited(handle, inherit != 0);
    Ok(Reply::Return(handle.0))
}

/// `shared` のハンドルを一つ閉じる。最後のハンドルなら、名前と状態 (mutex・タイマ) も消える。
///
/// # 契約
/// - 前: `shared` のハンドルは表から外した @caller
/// - 拒む: 登録が無ければ `state` の失敗、待っているスレッドのある mutex の最後のハンドルを閉じることは止める
/// - 後: ハンドルの分の合図の保持を放し、ハンドルの数が一つ減る @test(sake::guests mutex::the_default_host_matches_windows) @test(sake::guests waittimer::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 数を減らした後で止まる
pub(super) fn close(ctx: &mut Ctx<'_, '_, Kernel32>, shared: Shared) -> Result<(), End> {
    let (process, signal) = (ctx.process(), signal(ctx.dll(), shared)?);
    if ctx.dll_mut().objects.closed(shared)? == Closed::Last {
        match shared {
            Shared::Mutex(key) => mutex::forget(ctx.dll_mut(), key)?,
            Shared::Timer(object) => {
                let (kernel32, core, env) = ctx.parts();
                kernel32.waitables.forget(&mut core.cycles, env.kernel, object, None)?;
            }
            Shared::Event(_) | Shared::Semaphore(_) | Shared::Section(_) => {}
        }
    }
    // 合図はハンドルごとに保持したので、閉じたハンドルの分を放す。
    ctx.env().kernel.release_object(process, signal)?;
    Ok(())
}

#[cfg(kani)]
mod proofs;
