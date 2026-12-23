//! 名前付きのパイプを作ることと開くこと (kernel32 の CreateNamedPipeA と、パイプの名前の CreateFileA)。
//!
//! 引数・名前・同じ名前の二つ目以降の答えは Windows 実機 guest/npname.golden、つながりは guest/npstate.golden。

use super::link::{Link, Mode, Stage};
use super::names::{Place, place};
use super::{EndKey, Family, LinkKey, Pipes, Rights};
use crate::end::End;
use crate::guest::{Va, host_len};
use crate::host::FoldedPath;
use crate::win::abi::{self, Guest};
use crate::win::api::{Api, api, unsupported};
use crate::win::cases::Kernel32Case;
use crate::win::ctx::Ctx;
use crate::win::error::{INVALID_HANDLE_VALUE, WinError};
use crate::win::handles::Object;
use crate::win::kernel32::Kernel32;
use crate::win::kernel32::path::{MAX_PATH_CHARS, PathError, decode};
use crate::win::Reply;

/// 関数の表。
pub static APIS: [Api; 1] = [api!(Kernel32, "CreateNamedPipeA", create_named_pipe_a)];

/// ERROR_PRIVILEGE_NOT_HELD: 監査の記録を変える権利が無い。
const PRIVILEGE_NOT_HELD: WinError = WinError::code::<1314>();
/// 名前の長さの上限を超えると分かった名前を読む長さ (guest/npname.golden の name.long は 270 まで測った)。
const LONGEST_MEASURED: usize = 270;

/// PIPE_ACCESS_DUPLEX: 両方の向き (下位のビットがサーバーへ、上位がサーバーから)。
const DUPLEX: u32 = 3;
/// FILE_FLAG_FIRST_PIPE_INSTANCE。
const FIRST: u32 = 0x8_0000;
/// WRITE_DAC。
const WRITE_DAC: u32 = 0x4_0000;
/// ACCESS_SYSTEM_SECURITY。
const SYSTEM_SECURITY: u32 = 0x100_0000;
/// FILE_FLAG_OVERLAPPED。
const OVERLAPPED: u32 = 0x4000_0000;
/// FILE_FLAG_WRITE_THROUGH。
const WRITE_THROUGH: u32 = 0x8000_0000;

/// PIPE_NOWAIT。
const NOWAIT: u32 = 1;
/// PIPE_READMODE_MESSAGE。
const READ_MESSAGE: u32 = 2;
/// PIPE_TYPE_MESSAGE。
const MESSAGE: u32 = 4;
/// PIPE_REJECT_REMOTE_CLIENTS。
const LOCAL: u32 = 8;

/// CreateNamedPipe の開き方・作り・数の引数を確かめる。
///
/// # 契約
/// - 後: 向きが無いか、知らないビットか、バイトのパイプのメッセージの読み方か、1 から 255 の外の数なら ERROR_INVALID_PARAMETER、ACCESS_SYSTEM_SECURITY なら ERROR_PRIVILEGE_NOT_HELD、他は `None` @kani(named_pipe_arguments) @test(sake::guests npname::the_default_host_matches_windows)
///
/// 篩型で絞らない: 引数はどの値でも (ビットを見るだけ)
#[flux_rs::spec(fn(u32, u32, u32) -> Option<WinError>)]
const fn refused(open: u32, mode: u32, most: u32) -> Option<WinError> {
    let unknown = open & !(DUPLEX | FIRST | WRITE_DAC | SYSTEM_SECURITY | OVERLAPPED | WRITE_THROUGH) != 0 || mode & !(NOWAIT | READ_MESSAGE | MESSAGE | LOCAL) != 0;
    if unknown || open & DUPLEX == 0 || mode & (MESSAGE | READ_MESSAGE) == READ_MESSAGE || most == 0 || most > 255 {
        Some(WinError::INVALID_PARAMETER)
    } else if open & SYSTEM_SECURITY != 0 {
        Some(PRIVILEGE_NOT_HELD)
    } else {
        None
    }
}

/// サーバーの端の権利: 読む向きがあれば GENERIC_READ、書く向きがあれば GENERIC_WRITE の指す権利。
///
/// # 契約
/// - 後: `inward` なら READ と READ_ATTRIBUTES、`outward` なら WRITE と WRITE_ATTRIBUTES @kani(named_pipe_rights) @test(sake::guests npstate::the_default_host_matches_windows)
#[flux_rs::sig(fn(bool, bool) -> Rights)]
const fn served(inward: bool, outward: bool) -> Rights {
    let read = if inward { Rights::READ.with(Rights::READ_ATTRIBUTES) } else { Rights(0) };
    let write = if outward { Rights::WRITE.with(Rights::WRITE_ATTRIBUTES) } else { Rights(0) };
    read.with(write)
}

/// GENERIC_ALL と MAXIMUM_ALLOWED。
const EVERYTHING: u32 = 0x1000_0000 | 0x0200_0000;
/// GENERIC_READ。
const GENERIC_READ: u32 = 0x8000_0000;
/// GENERIC_WRITE。
const GENERIC_WRITE: u32 = 0x4000_0000;
/// CreateFile で求めて測った権利のビット (GENERIC_* と MAXIMUM_ALLOWED と、FILE_* と標準の権利)。
const MEASURED_ACCESS: u32 = 0xF200_0000 | 0x001F_01FF;

/// CreateFile の求めた権利 `access` で得る権利。
///
/// # 契約
/// - 拒む: 測っていないビットがあれば `None`
/// - 後: GENERIC_* を開いた権利。READ_ATTRIBUTES はいつも得る @kani(named_pipe_rights) @test(sake::guests npstate::the_default_host_matches_windows)
///
/// 篩型で絞らない: 権利はどの値でも (ビットを見るだけ)
#[flux_rs::spec(fn(u32) -> Option<Rights>)]
const fn asked(access: u32) -> Option<Rights> {
    if access & !MEASURED_ACCESS != 0 {
        return None;
    }
    let mut rights = Rights(access & 0x1FF).with(Rights::READ_ATTRIBUTES);
    if access & (EVERYTHING | GENERIC_READ) != 0 {
        rights = rights.with(Rights::READ);
    }
    if access & (EVERYTHING | GENERIC_WRITE) != 0 {
        rights = rights.with(Rights::WRITE).with(Rights::WRITE_ATTRIBUTES);
    }
    Some(rights)
}

/// CreateFile の開き方 `how` で、在るパイプを開くと覚える最後のエラー。
///
/// # 契約
/// - 拒む: CREATE_NEW・CREATE_ALWAYS・OPEN_EXISTING・OPEN_ALWAYS の他は `None`
/// - 後: OPEN_ALWAYS なら ERROR_ALREADY_EXISTS、他は 0 @kani(named_pipe_rights) @test(sake::guests npstate::the_default_host_matches_windows)
///
/// 篩型で絞らない: 開き方はどの値でも (比べるだけ)
#[flux_rs::spec(fn(u32) -> Option<WinError>)]
const fn opened(how: u32) -> Option<WinError> {
    match how {
        1..=3 => Some(WinError::SUCCESS),
        4 => Some(WinError::ALREADY_EXISTS),
        _ => None,
    }
}

impl Pipes {
    /// `name` の名前の、サーバーの端の開いているパイプ (作った順)。
    ///
    /// # 契約
    /// - 後: 名前が同じで、サーバーの端の開いているもの @test(sake::guests npname::the_default_host_matches_windows)
    fn under<'pipes>(&'pipes self, name: &'pipes FoldedPath) -> impl Iterator<Item = (LinkKey, &'pipes super::Pipe)> {
        self.links.iter().filter(move |(_, pipe)| pipe.served && pipe.name.as_ref() == Some(name)).map(|(key, pipe)| (*key, pipe))
    }

    /// `name` の名前に、向き `(inward, outward)` のパイプを作れるか。もうある名前なら、最初のパイプの作り。
    ///
    /// # 契約
    /// - 拒む: 作れる数を使いきっていれば ERROR_PIPE_BUSY、`first` か、向きが最初のパイプと違えば ERROR_ACCESS_DENIED
    /// - 後: 同じ名前のパイプがあればその作り、無ければ `None` @test(sake::guests npname::the_default_host_matches_windows)
    fn room_for(&self, name: &FoldedPath, first: bool, ways: (bool, bool)) -> Result<Result<Option<Family>, WinError>, End> {
        let Some((_, pipe)) = self.under(name).next() else { return Ok(Ok(None)) };
        let family = pipe.family;
        Ok(if self.instances(family)? >= family.most {
            Err(super::PIPE_BUSY)
        } else if first || (family.inward, family.outward) != ways {
            Err(WinError::ACCESS_DENIED)
        } else {
            Ok(Some(family))
        })
    }

    /// `name` の名前の、相手を待っている最初のパイプに、権利 `rights` でつなぐ。
    ///
    /// # 契約
    /// - 拒む: 名前が無ければ ERROR_FILE_NOT_FOUND、流れない向きの権利を求めれば ERROR_ACCESS_DENIED、待っているパイプが無ければ ERROR_PIPE_BUSY
    /// - 後: つながった端 @test(sake::guests npstate::the_default_host_matches_windows) @test(sake::guests npname::the_default_host_matches_windows)
    /// - 変える: self
    /// - 失敗: 何も変えない
    fn enter(&mut self, name: &FoldedPath, rights: Rights) -> Result<(LinkKey, EndKey), WinError> {
        let Some((_, pipe)) = self.under(name).next() else { return Err(WinError::FILE_NOT_FOUND) };
        let family = pipe.family;
        if rights.has(Rights::READ) && !family.outward || rights.has(Rights::WRITE) && !family.inward {
            return Err(WinError::ACCESS_DENIED);
        }
        let free = self.under(name).find(|(_, pipe)| pipe.link.stage() == Stage::Listening).map(|(key, _)| key);
        free.and_then(|key| Some((key, self.join(key, rights)?))).ok_or(super::PIPE_BUSY)
    }
}

/// `CreateNamedPipeA(名前, 開き方, 作り, 数, 書く側の大きさ, 読む側の大きさ, 待つ時間, SECURITY_ATTRIBUTES)`。
///
/// # 契約
/// - 拒む: [`crate::win::security::attributes`] の拒む SECURITY_ATTRIBUTES、FILE_FLAG_OVERLAPPED の端、270 より長い名前、[`place`] と文字にできない名前は `Unsupported`。ハンドルが尽きれば `End`
/// - 後: 相手を待つパイプを作ってサーバーの端のハンドルを返す。最後のエラーは、新しい名前なら 0、もうある名前なら ERROR_ALREADY_EXISTS (向きの他の作りと数は最初のパイプのまま)。[`refused`] の引数と [`Pipes::room_for`] の断る名前はそのエラー、NULL・空・259 より長い名前と装置の下の名前は ERROR_PATH_NOT_FOUND、無い装置は ERROR_FILE_NOT_FOUND、他の名前は ERROR_INVALID_NAME で INVALID_HANDLE_VALUE @test(sake::guests npname::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — パイプを作った後でハンドルが尽きるか、最後のエラーを書く途中で止まる
/// - 順序: 引数 → 名前 → 数 → 向き
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, [u32; 8]) -> Result<Reply, End>)]
fn create_named_pipe_a(ctx: &mut Ctx<'_, '_, Kernel32>, [name, open, mode, most, out_size, in_size, _timeout, security]: [u32; 8]) -> Result<Reply, End> {
    const API: &str = "CreateNamedPipeA";
    if let Some(error) = refused(open, mode, most) {
        return ctx.fail(error, INVALID_HANDLE_VALUE);
    }
    let inherit = security != 0 && crate::win::security::attributes(ctx.process(), ctx.env(), API, security)?;
    if name == 0 {
        return ctx.fail(WinError::PATH_NOT_FOUND, INVALID_HANDLE_VALUE);
    }
    let at = ctx.at();
    let bytes = match abi::read_name(ctx.process(), ctx.env(), Va::new(name), LONGEST_MEASURED, unsupported(API, Kernel32Case::NameOverMaxPath)).or_raise(at)? {
        Ok(bytes) => bytes,
        Err(reply) => return Ok(reply),
    };
    if bytes.is_empty() || bytes.len() > MAX_PATH_CHARS {
        return ctx.fail(WinError::PATH_NOT_FOUND, INVALID_HANDLE_VALUE);
    }
    let name = match placed(&bytes, ctx.core().code_page).map_err(|case| unsupported(API, case))? {
        Place::Pipe(name) => name,
        Place::Host(_) | Place::Root | Place::Elsewhere => return ctx.fail(WinError::INVALID_NAME, INVALID_HANDLE_VALUE),
        Place::Device(true) => return ctx.fail(WinError::PATH_NOT_FOUND, INVALID_HANDLE_VALUE),
        Place::Device(false) => return ctx.fail(WinError::FILE_NOT_FOUND, INVALID_HANDLE_VALUE),
    };
    let ways = (open & 1 != 0, open & 2 != 0);
    let before = match ctx.dll().pipes.room_for(&name, open & FIRST != 0, ways)? {
        Ok(before) => before,
        Err(error) => return ctx.fail(error, INVALID_HANDLE_VALUE),
    };
    if open & OVERLAPPED != 0 {
        return Err(unsupported(API, Kernel32Case::OverlappedPipe));
    }
    let message = mode & MESSAGE != 0;
    let pipes = &mut ctx.dll_mut().pipes;
    let family = match before {
        // 測ったのは、メッセージのパイプの名前にバイトのパイプを足すこと。
        Some(family) if message && !family.message => return Err(unsupported(API, Kernel32Case::MessagePipeAfterBytes)),
        Some(family) => family,
        None => Family { number: pipes.fresh(), message, local: mode & LOCAL != 0, inward: ways.0, outward: ways.1, most },
    };
    let way = Mode { message: mode & READ_MESSAGE != 0, nowait: mode & NOWAIT != 0 };
    let link = Link::new(family.message, [host_len(in_size), host_len(out_size)], way, true);
    let end = pipes.serve(link, family, Some(name), [out_size, in_size], served(ways.0, ways.1));
    let error = if before.is_some() { WinError::ALREADY_EXISTS } else { WinError::SUCCESS };
    given(ctx, end, inherit, error)
}

/// ANSI の名前 `bytes` の指す所。
///
/// # 契約
/// - 拒む: 文字にできない名前と [`place`] の拒む名前
/// - 後: [`place`] の答え @test(sake::guests npname::the_default_host_matches_windows)
fn placed(bytes: &[u8], code_page: crate::run::CodePage) -> Result<Place, Kernel32Case> {
    match decode(bytes, code_page).and_then(|units| place(&units)) {
        Ok(place) => Ok(place),
        Err(PathError::Unsupported(case)) => Err(case),
        Err(PathError::Guest(_)) => Ok(Place::Elsewhere),
    }
}

/// 端 `end` のハンドルを作って返す。
///
/// # 契約
/// - 拒む: ハンドルが尽きれば `End`
/// - 後: `inherit` の継承の印を付けたハンドル。最後のエラーは `error` @test(sake::guests npname::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — ハンドルを作った後で最後のエラーを書く途中で止まる
fn given(ctx: &mut Ctx<'_, '_, Kernel32>, end: EndKey, inherit: bool, error: WinError) -> Result<Reply, End> {
    let handle = ctx.parts().1.handles.insert(Object::Pipe(end)).ok_or(End::Limit(kome::Resource::HostMemory))?;
    ctx.parts().1.handles.set_inherited(handle, inherit);
    ctx.set_last_error(error)?;
    Ok(Reply::Return(handle.0))
}

/// CreateFile で開き方に添える、パイプで測った旗: 属性・FILE_FLAG_BACKUP_SEMANTICS・SECURITY_SQOS_PRESENT とその段階。
const MEASURED_FLAGS: u32 = 0x0200_0000 | 0x001F_0000 | 0x80;

/// パイプの名前を開く CreateFileA。パイプの名前でなければ `None`。
///
/// # 契約
/// - 拒む: FILE_FLAG_OVERLAPPED と、測っていない旗と権利は `Unsupported`。ハンドルが尽きれば `End`
/// - 後: 相手を待っている最初のパイプにつながった端のハンドル (共有は見ない)。開き方が合わなければ ERROR_INVALID_PARAMETER、他は [`Pipes::enter`] のエラーで INVALID_HANDLE_VALUE @test(sake::guests npstate::the_default_host_matches_windows) @test(sake::guests npname::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — つながった後でハンドルが尽きるか、待っているスレッドを起こす途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, &str, (u32, u32, bool, u32, u32)) -> Result<Option<Reply>, End>)]
pub(in crate::win::kernel32) fn open(ctx: &mut Ctx<'_, '_, Kernel32>, api: &'static str, (name, access, inherit, how, flags): (u32, u32, bool, u32, u32)) -> Result<Option<Reply>, End> {
    let separators = [*b"\\\\", *b"//", *b"\\/", *b"/\\"];
    let mut head = [0; 2];
    if abi::read_into(ctx.process(), ctx.env(), Va::new(name), &mut head).or_fault()?.is_err() || !separators.contains(&head) {
        return Ok(None);
    }
    let at = ctx.at();
    let bytes = match crate::win::kernel32::folders::read_name(ctx.process(), ctx.env(), at, api, name)? {
        Ok(bytes) => bytes,
        Err(reply) => return Ok(Some(reply)),
    };
    let name = match placed(&bytes, ctx.core().code_page) {
        Ok(Place::Pipe(name) | Place::Host(name)) => name,
        Ok(Place::Root | Place::Device(_) | Place::Elsewhere) | Err(_) => return Ok(None),
    };
    let Some(error) = opened(how) else { return ctx.fail(WinError::INVALID_PARAMETER, INVALID_HANDLE_VALUE).map(Some) };
    if flags & OVERLAPPED != 0 {
        return Err(unsupported(api, Kernel32Case::OverlappedPipe));
    }
    if flags & !MEASURED_FLAGS != 0 {
        return Err(unsupported(api, Kernel32Case::OtherFileAttributes));
    }
    let rights = asked(access).ok_or(unsupported(api, Kernel32Case::OtherAccess))?;
    let (dll, _, env) = ctx.parts();
    match dll.pipes.enter(&name, rights) {
        Ok((key, end)) => {
            super::advance(dll, env, key, None)?;
            given(ctx, end, inherit, error).map(Some)
        }
        Err(error) => ctx.fail(error, INVALID_HANDLE_VALUE).map(Some),
    }
}

#[cfg(kani)]
mod proofs;
