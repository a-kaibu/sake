//! デスクトップとウィンドウステーション (user32 の `GetThreadDesktop`・`GetProcessWindowStation`・`GetUserObjectInformationA`・
//! `GetUserObjectInformationW`)。Windows 実機 (808、guest/deskname.golden) で測った:
//!
//! - どちらも尋ねるたびに同じハンドルを返し、最後のエラーは変えない。デスクトップの名前は `Default`、ウィンドウステーションは `WinSta0`。
//! - 名前か種類の文字列の入る入れ物なら TRUE で、大きさは A 版は ANSI の、W 版は UTF-16 の (終わりの 0 を含む) バイト。入らなければ
//!   ERROR_INSUFFICIENT_BUFFER で何も書かず、大きさは A 版でも UTF-16 のもの。
//! - NULL のハンドルは何も書かず、最後のエラーも変えずに FALSE。イベントのハンドルは大きさに 0 を書いて ERROR_INVALID_FUNCTION。

#[cfg(kani)]
mod proofs;

use sake_save::Save;
use crate::end::End;
use crate::guest::Va;
use crate::win::Reply;
use crate::win::abi::{self, Guest};
use crate::win::api::{Api, FALSE, TRUE, api, unsupported};
use crate::win::args::{DataLength, Index, ThreadNumber};
use crate::win::cases::User32Case;
use crate::win::ctx::Ctx;
use crate::win::error::WinError;
use crate::win::handles::Handle as KernelHandle;
use crate::win::handles::{Handle, Object};
use crate::win::kernel32::folders::Chars;
use crate::win::user32::User;

/// 関数の表。
pub static APIS: [Api; 4] = [
    api!(User32, "GetProcessWindowStation", get_process_window_station),
    api!(User32, "GetThreadDesktop", get_thread_desktop),
    api!(User32, "GetUserObjectInformationA", get_user_object_information_a),
    api!(User32, "GetUserObjectInformationW", get_user_object_information_w),
];

/// UOI_NAME。
const NAME: u32 = 2;
/// UOI_TYPE。
const TYPE: u32 = 3;

/// 渡したハンドル (初めて尋ねたときに作り、閉じない)。
#[derive(Debug, Default, Save)]
pub struct Handed {
    #[save(1)]
    desktop: Option<Handle>,
    #[save(2)]
    station: Option<Handle>,
}

impl Handed {
    /// `named` の渡したハンドル。
    ///
    /// # 契約
    /// - 拒む: まだ渡していなければ `None`
    /// - 後: 覚えているハンドル @test(sake::guests deskname::the_default_host_matches_windows)
    const fn given(&self, named: Named) -> Option<Handle> {
        match named {
            Named::Desktop => self.desktop,
            Named::Station => self.station,
        }
    }

    /// `named` のハンドルとして `handle` を覚える。
    ///
    /// # 契約
    /// - 後: `named` の渡したハンドルは `handle` になる @test(sake::guests deskname::the_default_host_matches_windows)
    /// - 変える: self
    const fn keep(&mut self, named: Named, handle: Handle) {
        match named {
            Named::Desktop => self.desktop = Some(handle),
            Named::Station => self.station = Some(handle),
        }
    }
}

/// 名前のある user32 のもの。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Named {
    Desktop,
    Station,
}

impl Named {
    /// `index` (UOI_NAME・UOI_TYPE) の文字列。
    ///
    /// # 契約
    /// - 拒む: 他の `index` は `None`
    /// - 後: 名前か種類 (ASCII) @kani(user_object_texts) @test(sake::guests deskname::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 番号はどの値でも (表と比べるだけ)
    const fn text(self, index: u32) -> Option<&'static str> {
        match (self, index) {
            (Named::Desktop, NAME) => Some("Default"),
            (Named::Desktop, TYPE) => Some("Desktop"),
            (Named::Station, NAME) => Some("WinSta0"),
            (Named::Station, TYPE) => Some("WindowStation"),
            _ => None,
        }
    }
}

/// 長さ `len` の ASCII の文字列を `length` バイトの入れ物へ書くときの答え: 入るなら `Ok`、入らなければ `Err`。どちらも `*needed` に書く大きさ。
///
/// # 契約
/// - 拒む: 終わりの 0 を含めた文字列が入らなければ、UTF-16 の大きさの `Err`
/// - 後: 入れば、`chars` の大きさの `Ok` @kani(user_object_sizes) @test(sake::guests deskname::the_default_host_matches_windows)
///
/// 篩型で絞らない: 長さはどの値でも (比べるだけ)
const fn sized(len: u32, chars: Chars, length: u32) -> Result<u32, u32> {
    let units = len.saturating_add(1);
    let wide = units.saturating_mul(2);
    let needed = match chars {
        Chars::Ansi => units,
        Chars::Wide => wide,
    };
    if length < needed { Err(wide) } else { Ok(needed) }
}

/// `named` の覚えているハンドルか、無ければ作ったハンドル。
///
/// # 契約
/// - 拒む: ハンドルの表が尽きたら `End`
/// - 後: 二度目からは同じハンドル @test(sake::guests deskname::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — ハンドルの表が尽きて止まる
fn handed(ctx: &mut Ctx<'_, '_, User>, named: Named) -> Result<Reply, End> {
    let (user, core, _) = ctx.parts();
    if let Some(handle) = user.station.given(named) {
        return Ok(Reply::Return(handle.0));
    }
    let object = match named {
        Named::Desktop => Object::Desktop,
        Named::Station => Object::Station,
    };
    let handle = core.handles.insert(object).ok_or(End::Limit(kome::Resource::Objects))?;
    user.station.keep(named, handle);
    Ok(Reply::Return(handle.0))
}

/// # 契約
/// - 拒む: ハンドルの表が尽きたら `End`
/// - 後: プロセスのウィンドウステーションの、いつも同じハンドル (最後のエラーは変えない) @test(sake::guests deskname::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — ハンドルの表が尽きて止まる
fn get_process_window_station(ctx: &mut Ctx<'_, '_, User>, (): ()) -> Result<Reply, End> {
    handed(ctx, Named::Station)
}

/// # 契約
/// - 拒む: 0 でない、プロセスのスレッドでない番号 (Windows で測っていない) は `Unsupported`。ハンドルの表が尽きたら `End`
/// - 後: プロセスのスレッドの番号なら、いつも同じデスクトップのハンドル。0 は NULL (どちらも最後のエラーは変えない) @test(sake::guests deskname::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — ハンドルの表が尽きて止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, (ThreadNumber,)) -> Result<Reply, End>)]
fn get_thread_desktop(ctx: &mut Ctx<'_, '_, User>, (thread,): (ThreadNumber,)) -> Result<Reply, End> {
    if thread.0 == 0 {
        return Ok(Reply::Return(0));
    }
    if !ctx.core().threads.values().any(|entry| entry.id == thread.0) {
        return Err(unsupported("GetThreadDesktop", User32Case::DesktopOfOtherThread));
    }
    handed(ctx, Named::Desktop)
}

/// GetUserObjectInformation の引数。
struct Query {
    object: u32,
    index: u32,
    data: u32,
    length: u32,
    needed: u32,
}

/// `*needed` に大きさを書く (NULL なら書かない)。
///
/// # 契約
/// - 拒む: 書けない受け取り先は `api` の `Unsupported`
/// - 後: `needed` が NULL でなければ `size` を書く @test(sake::guests deskname::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: 番地や語はどの値でも (ゲストのメモリを読み書きするだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, &str, u32, u32) -> Result<(), End>)]
fn put_needed(ctx: &mut Ctx<'_, '_, User>, api: &'static str, needed: u32, size: u32) -> Result<(), End> {
    if needed == 0 {
        return Ok(());
    }
    abi::write_u32(ctx.process(), ctx.env(), Va::new(needed), size).or_unsupported(api, User32Case::UnwritableReceiver)
}

/// A 版か W 版の GetUserObjectInformation。
///
/// # 契約
/// - 拒む: 名前と種類の他の `index`、デスクトップ・ウィンドウステーション・イベントでないハンドル (どちらも Windows で測っていない)、書けない受け取り先は `api` の `Unsupported`
/// - 後: NULL のハンドルは何も書かず FALSE (最後のエラーは変えない)。イベントは `*needed` に 0 を書いて ERROR_INVALID_FUNCTION で FALSE。他は文字列が入れば書いて TRUE (最後のエラーは変えない)、入らなければ ERROR_INSUFFICIENT_BUFFER で FALSE。`*needed` は [`sized`] の大きさ @test(sake::guests deskname::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
fn information(ctx: &mut Ctx<'_, '_, User>, api: &'static str, chars: Chars, query: &Query) -> Result<Reply, End> {
    if query.object == 0 {
        return Ok(Reply::Return(FALSE));
    }
    let named = match ctx.core().handles.get(Handle(query.object)) {
        Some(Object::Desktop) => Named::Desktop,
        Some(Object::Station) => Named::Station,
        Some(Object::Event(_)) => {
            put_needed(ctx, api, query.needed, 0)?;
            return ctx.fail(WinError::INVALID_FUNCTION, FALSE);
        }
        Some(Object::Null | Object::ConsoleOutput(_) | Object::Pipe(_) | Object::File(_) | Object::Key(..) | Object::Thread(_) | Object::Process(_) | Object::Mutex(_) | Object::Semaphore(_) | Object::Timer(_) | Object::ChildProcess(_) | Object::ChildThread(_) | Object::Token(_) | Object::Socket(_) | Object::Section(..) | Object::Snapshot(_) | Object::Change(_) | Object::Port(_)) | None => {
            return Err(unsupported(api, User32Case::InformationOfOtherObject));
        }
    };
    let text = named.text(query.index).ok_or(unsupported(api, User32Case::OtherObjectInformation))?;
    let len = u32::try_from(text.len()).map_err(|_| crate::win::state("名前の長さ"))?;
    match sized(len, chars, query.length) {
        Ok(size) => {
            let bytes: Vec<u8> = match chars {
                Chars::Ansi => text.bytes().chain([0]).collect(),
                Chars::Wide => text.encode_utf16().chain([0]).flat_map(u16::to_le_bytes).collect(),
            };
            abi::write_bytes(ctx.process(), ctx.env(), Va::new(query.data), &bytes).or_unsupported(api, User32Case::UnwritableReceiver)?;
            put_needed(ctx, api, query.needed, size)?;
            Ok(Reply::Return(TRUE))
        }
        Err(size) => {
            put_needed(ctx, api, query.needed, size)?;
            ctx.fail(WinError::INSUFFICIENT_BUFFER, FALSE)
        }
    }
}

/// # 契約
/// - 拒む: [`information`] の拒むもの
/// - 後: [`information`] の A 版の答え @test(sake::guests deskname::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, (KernelHandle, Index, Va, DataLength, Va)) -> Result<Reply, End>)]
fn get_user_object_information_a(ctx: &mut Ctx<'_, '_, User>, (object, index, data, length, needed): (KernelHandle, Index, Va, DataLength, Va)) -> Result<Reply, End> {
    information(ctx, "GetUserObjectInformationA", Chars::Ansi, &Query { object: object.0, index: index.0, data: data.get(), length: length.0, needed: needed.get() })
}

/// # 契約
/// - 拒む: [`information`] の拒むもの
/// - 後: [`information`] の W 版の答え @test(sake::guests deskname::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, (KernelHandle, Index, Va, DataLength, Va)) -> Result<Reply, End>)]
fn get_user_object_information_w(ctx: &mut Ctx<'_, '_, User>, (object, index, data, length, needed): (KernelHandle, Index, Va, DataLength, Va)) -> Result<Reply, End> {
    information(ctx, "GetUserObjectInformationW", Chars::Wide, &Query { object: object.0, index: index.0, data: data.get(), length: length.0, needed: needed.get() })
}
