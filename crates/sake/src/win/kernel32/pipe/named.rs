//! 名前付きのパイプを作ることと開くこと (kernel32 の CreateNamedPipeA と、パイプの名前の CreateFileA)。
//!
//! 引数・名前・同じ名前の二つ目以降の答えは Windows 実機 guest/npname.golden、つながりは guest/npstate.golden。

use crate::win::args::{AccessMask, DataLength, Flags, Millis, Number};
use sake_kernel32_core::pipe::link::{Link, Mode, Stage};
use super::names::{Place, exact, place};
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
use crate::win::kernel32::folders::Chars;
use crate::win::kernel32::names::name_page;
use crate::win::kernel32::path::{MAX_PATH_CHARS, PathError, decode, separator};
use crate::win::{Reply, access_violation, state};

/// 関数の表。
pub static APIS: [Api; 2] = [api!(Kernel32, "CreateNamedPipeA", create_named_pipe_a), api!(Kernel32, "CreateNamedPipeW", create_named_pipe_w)];

/// ERROR_PRIVILEGE_NOT_HELD: 監査の記録を変える権利が無い。
const PRIVILEGE_NOT_HELD: WinError = WinError::code::<1314>();
/// 名前の長さの上限を超えると分かった名前を読む長さ (guest/npopen.golden の long.* は 300 まで測った)。
const LONGEST_MEASURED: usize = 300;

/// 待つ時間を決めずに作ったパイプの空きを待つミリ秒。
pub(super) const DEFAULT_PATIENCE: u32 = 50;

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
/// - 拒む: 作れる引数なら `None`
/// - 後: 向きが無いか、知らないビットか、バイトのパイプのメッセージの読み方か、1 から 255 の外の数なら ERROR_INVALID_PARAMETER、ACCESS_SYSTEM_SECURITY なら ERROR_PRIVILEGE_NOT_HELD @kani(named_pipe_arguments) @test(sake::guests npname::the_default_host_matches_windows)
///
/// 篩型で絞らない: 引数はどの値でも (ビットを見るだけ)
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
const fn opened(how: u32) -> Option<WinError> {
    match how {
        1..=3 => Some(WinError::SUCCESS),
        4 => Some(WinError::ALREADY_EXISTS),
        _ => None,
    }
}

impl Pipes {
    /// `name` の名前に、向き `(inward, outward)` のパイプを作れるか。もうある名前なら、最初のパイプの作り。
    ///
    /// # 契約
    /// - 拒む: 作れる数を使いきっていれば ERROR_PIPE_BUSY、`first` か、向きが最初のパイプと違えば ERROR_ACCESS_DENIED
    /// - 後: 同じ名前のパイプがあればその作り、無ければ `None` @test(sake::guests npname::the_default_host_matches_windows)
    fn room_for(&self, name: &FoldedPath, first: bool, ways: (bool, bool)) -> Result<Result<Option<Family>, WinError>, End> {
        let Some(family) = self.links.values().find(|pipe| pipe.served && pipe.name.as_ref() == Some(name)).map(|pipe| pipe.family) else { return Ok(Ok(None)) };
        Ok(if self.instances(family)? >= family.most {
            Err(super::PIPE_BUSY)
        } else if first || (family.inward, family.outward) != ways {
            Err(WinError::ACCESS_DENIED)
        } else {
            Ok(Some(family))
        })
    }

    /// `name` の名前の、権利 `rights` でつなげる、相手を待っている最初のパイプ。
    ///
    /// # 契約
    /// - 拒む: 名前が無ければ ERROR_FILE_NOT_FOUND、流れない向きの権利を求めれば ERROR_ACCESS_DENIED、待っているパイプが無ければ ERROR_PIPE_BUSY
    /// - 後: 待っているもののうち最初に作ったもの @test(sake::guests npstate::the_default_host_matches_windows) @test(sake::guests npname::the_default_host_matches_windows)
    fn free(&self, name: &FoldedPath, rights: Rights) -> Result<LinkKey, WinError> {
        let mut family = None;
        let mut free = None;
        for (key, pipe) in &self.links {
            if pipe.served && pipe.name.as_ref() == Some(name) {
                family = family.or(Some(pipe.family));
                if pipe.link.stage() == Stage::Listening {
                    free = free.or(Some(*key));
                }
            }
        }
        let Some(family) = family else { return Err(WinError::FILE_NOT_FOUND) };
        if rights.has(Rights::READ) && !family.outward || rights.has(Rights::WRITE) && !family.inward {
            return Err(WinError::ACCESS_DENIED);
        }
        free.ok_or(super::PIPE_BUSY)
    }
}

/// 名前 `units` が MAX_PATH の上限に掛かるか。`\\?\` の名前は掛からない。
///
/// # 契約
/// - 後: 259 より長く、`\\?\` で始まらないか @test(sake::guests npopen::the_default_host_matches_windows)
///
/// 篩型で絞らない: 名前はどの単位の列でも (長さと頭を比べるだけ)
fn overlong(units: &[u16]) -> bool {
    units.len() > MAX_PATH_CHARS && !exact(units)
}

/// CreateNamedPipe の引数。
type NewPipe = (Va, Flags, Flags, Number, DataLength, DataLength, Millis, Va);

/// `CreateNamedPipeA(名前, 開き方, 作り, 数, 書く側の大きさ, 読む側の大きさ, 待つ時間, SECURITY_ATTRIBUTES)`。
///
/// # 契約
/// - 拒む: [`create`] の拒むもの
/// - 後: [`create`] と同じ (名前は既定の ANSI コードページ) @test(sake::guests npname::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — [`create`] に従う
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, (Va, Flags, Flags, Number, DataLength, DataLength, Millis, Va)) -> Result<Reply, End>)]
fn create_named_pipe_a(ctx: &mut Ctx<'_, '_, Kernel32>, args: (Va, Flags, Flags, Number, DataLength, DataLength, Millis, Va)) -> Result<Reply, End> {
    create(ctx, "CreateNamedPipeA", Chars::Ansi, args)
}

/// `CreateNamedPipeW(名前, 開き方, 作り, 数, 書く側の大きさ, 読む側の大きさ, 待つ時間, SECURITY_ATTRIBUTES)`。
///
/// # 契約
/// - 拒む: [`create`] の拒むもの
/// - 後: CreateNamedPipeA と同じ (名前は UTF-16) @test(sake::guests npopen::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — [`create`] に従う
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, (Va, Flags, Flags, Number, DataLength, DataLength, Millis, Va)) -> Result<Reply, End>)]
fn create_named_pipe_w(ctx: &mut Ctx<'_, '_, Kernel32>, args: (Va, Flags, Flags, Number, DataLength, DataLength, Millis, Va)) -> Result<Reply, End> {
    create(ctx, "CreateNamedPipeW", Chars::Wide, args)
}

/// A 版か W 版の CreateNamedPipe。
///
/// # 契約
/// - 拒む: [`crate::win::security::attributes`] の拒む SECURITY_ATTRIBUTES、FILE_FLAG_OVERLAPPED の端、300 より長い名前、[`place`] と文字にできない名前は `Unsupported`。ハンドルが尽きれば `End`
/// - 後: 相手を待つパイプを作ってサーバーの端のハンドルを返す。最後のエラーは、新しい名前なら 0、もうある名前なら ERROR_ALREADY_EXISTS (向きの他の作りと数は最初のパイプのまま)。[`refused`] の引数と [`Pipes::room_for`] の断る名前はそのエラー、NULL・空・259 より長い `\\?\` でない名前と装置の下の名前は ERROR_PATH_NOT_FOUND、無い装置は ERROR_FILE_NOT_FOUND、他の名前は ERROR_INVALID_NAME で INVALID_HANDLE_VALUE @test(sake::guests npname::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — パイプを作った後でハンドルが尽きるか、最後のエラーを書く途中で止まる
/// - 順序: 引数 → 名前 → 数 → 向き
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, &str, Chars, NewPipe) -> Result<Reply, End>)]
fn create(ctx: &mut Ctx<'_, '_, Kernel32>, api: &'static str, chars: Chars, (name, open, mode, most, out_size, in_size, timeout, security): NewPipe) -> Result<Reply, End> {
    if let Some(error) = refused(open.0, mode.0, most.0) {
        return ctx.fail(error, INVALID_HANDLE_VALUE);
    }
    let inherit = security.get() != 0 && crate::win::security::attributes(ctx.process(), ctx.env(), api, security.get())?;
    if name.get() == 0 {
        return ctx.fail(WinError::PATH_NOT_FOUND, INVALID_HANDLE_VALUE);
    }
    let units = match read(ctx, api, name, chars)? {
        Ok(units) => units,
        Err(reply) => return Ok(reply),
    };
    if units.is_empty() || overlong(&units) {
        return ctx.fail(WinError::PATH_NOT_FOUND, INVALID_HANDLE_VALUE);
    }
    let name = match placed(&units).map_err(|case| unsupported(api, case))? {
        Place::Pipe(name) => name,
        Place::Host(_) | Place::Root(_) | Place::Elsewhere => return ctx.fail(WinError::INVALID_NAME, INVALID_HANDLE_VALUE),
        Place::Device(true) => return ctx.fail(WinError::PATH_NOT_FOUND, INVALID_HANDLE_VALUE),
        Place::Device(false) => return ctx.fail(WinError::FILE_NOT_FOUND, INVALID_HANDLE_VALUE),
    };
    let ways = (open.0 & 1 != 0, open.0 & 2 != 0);
    let before = match ctx.dll().pipes.room_for(&name, open.0 & FIRST != 0, ways)? {
        Ok(before) => before,
        Err(error) => return ctx.fail(error, INVALID_HANDLE_VALUE),
    };
    let overlapped = open.0 & OVERLAPPED != 0;
    let message = mode.0 & MESSAGE != 0;
    let lamp = super::later::lamp(ctx, overlapped)?;
    let pipes = &mut ctx.dll_mut().pipes;
    let family = match before {
        // 測ったのは、メッセージのパイプの名前にバイトのパイプを足すこと。
        Some(family) if message && !family.message => return Err(unsupported(api, Kernel32Case::MessagePipeAfterBytes)),
        Some(family) => family,
        None => Family { number: pipes.fresh(), message, local: mode.0 & LOCAL != 0, inward: ways.0, outward: ways.1, most: most.0, patience: if timeout.0 == 0 { DEFAULT_PATIENCE } else { timeout.0 } },
    };
    let way = Mode { message: mode.0 & READ_MESSAGE != 0, nowait: mode.0 & NOWAIT != 0 };
    let link = Link::new(family.message, [host_len(in_size.0), host_len(out_size.0)], way, !overlapped);
    let end = pipes.serve(link, family, Some(name.clone()), [out_size.0, in_size.0], (served(ways.0, ways.1), Some(lamp)));
    let (dll, _, env) = ctx.parts();
    super::waits::stir(dll, env, &name)?;
    let error = if before.is_some() { WinError::ALREADY_EXISTS } else { WinError::SUCCESS };
    given(ctx, end, inherit, error)
}

/// A 版か W 版の関数 `api` の、パイプを指す名前の引数 `name` を UTF-16 の単位で読む。
///
/// # 契約
/// - 拒む: NULL の名前と、測った長さ (300) を超える名前と、文字にできない名前は `Unsupported`
/// - 後: 名前の単位。読めなければ access violation の答え @test(sake::guests npname::the_default_host_matches_windows) @test(sake::guests npopen::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 名前を読む途中で止まる
///
/// 篩型で絞らない: 番地はどの値でも (32 ビットの空間全体)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, &str, Va, Chars) -> Result<Result<Vec<u16>, Reply>, End>)]
pub(super) fn read(ctx: &mut Ctx<'_, '_, Kernel32>, api: &'static str, name: Va, chars: Chars) -> Result<Result<Vec<u16>, Reply>, End> {
    if name.get() == 0 {
        return Err(unsupported(api, Kernel32Case::NullName));
    }
    if chars == Chars::Wide {
        let eip = ctx.at().eip;
        return match abi::read_wide(ctx.process(), ctx.env(), name, LONGEST_MEASURED.saturating_add(1)).or_fault()? {
            Ok(Some(text)) => Ok(Ok(text.units().to_vec())),
            Ok(None) => Err(unsupported(api, Kernel32Case::NameOverMaxPath)),
            Err(fault) => Ok(Err(Reply::Raise(access_violation(eip, fault)))),
        };
    }
    let at = ctx.at();
    let bytes = match abi::read_name(ctx.process(), ctx.env(), name, LONGEST_MEASURED, unsupported(api, Kernel32Case::NameOverMaxPath)).or_raise(at)? {
        Ok(bytes) => bytes,
        Err(reply) => return Ok(Err(reply)),
    };
    match decode(&bytes, name_page(ctx)) {
        Ok(units) => Ok(Ok(units)),
        Err(PathError::Unsupported(case)) => Err(unsupported(api, case)),
        Err(PathError::Guest(_)) => Ok(Ok(Vec::new())),
    }
}

/// 名前 `units` の指す所。
///
/// # 契約
/// - 拒む: [`place`] の拒む名前
/// - 後: [`place`] の答え @test(sake::guests npname::the_default_host_matches_windows)
///
/// 篩型で絞らない: 名前はどの単位の列でも (読み取るだけ)
pub(super) fn placed(units: &[u16]) -> Result<Place, Kernel32Case> {
    match place(units) {
        Ok(place) => Ok(place),
        Err(PathError::Unsupported(case)) => Err(case),
        Err(PathError::Guest(_)) => Ok(Place::Elsewhere),
    }
}

/// 関数 `api` の名前の引数 `name` が二つの区切りで始まるか (装置と他の計算機の名前)。
///
/// # 契約
/// - 拒む: ゲストのメモリを扱えなければ `End` (読めない番地は偽)
/// - 後: 読めて、二つの区切りで始まるか @test(sake::guests npname::the_default_host_matches_windows) @test(sake::guests npopen::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 名前を読む途中で止まる
///
/// 篩型で絞らない: 番地はどの値でも (32 ビットの空間全体)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, Va, Chars) -> Result<bool, End>)]
fn doubled(ctx: &mut Ctx<'_, '_, Kernel32>, name: Va, chars: Chars) -> Result<bool, End> {
    let mut head = [0; 4];
    let wide = chars == Chars::Wide;
    let Some(read) = head.get_mut(..if wide { 4 } else { 2 }) else { return Ok(false) };
    if abi::read_into(ctx.process(), ctx.env(), name, read).or_fault()?.is_err() {
        return Ok(false);
    }
    let [one, two, three, four] = head;
    let units = if wide { [u16::from_le_bytes([one, two]), u16::from_le_bytes([three, four])] } else { [u16::from(one), u16::from(two)] };
    Ok(units.into_iter().all(separator))
}

/// A 版か W 版の関数 `api` の名前の引数 `name` が、パイプの名前ならその名前。
///
/// # 契約
/// - 拒む: [`read`] の拒む名前
/// - 後: `\\.\pipe\` か `\\localhost\pipe\` の下ならその名前 (259 より長く `\\?\` でなければ ERROR_PATH_NOT_FOUND)、他は `None`。読めなければ access violation の答え @test(sake::guests npname::the_default_host_matches_windows) @test(sake::guests npopen::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 名前を読む途中で止まる
///
/// 篩型で絞らない: 番地はどの値でも (32 ビットの空間全体)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, &str, Va, Chars) -> Result<Result<Option<Result<FoldedPath, WinError>>, Reply>, End>)]
fn piped(ctx: &mut Ctx<'_, '_, Kernel32>, api: &'static str, name: Va, chars: Chars) -> Result<Result<Option<Result<FoldedPath, WinError>>, Reply>, End> {
    if !doubled(ctx, name, chars)? {
        return Ok(Ok(None));
    }
    let units = match read(ctx, api, name, chars)? {
        Ok(units) => units,
        Err(reply) => return Ok(Err(reply)),
    };
    Ok(Ok(match placed(&units) {
        Ok(Place::Pipe(_) | Place::Host(_)) if overlong(&units) => Some(Err(WinError::PATH_NOT_FOUND)),
        Ok(Place::Pipe(name) | Place::Host(name)) => Some(Ok(name)),
        Ok(Place::Root(_) | Place::Device(_) | Place::Elsewhere) | Err(_) => None,
    }))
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

/// パイプの名前を開く CreateFile。パイプの名前でなければ `None`。
///
/// # 契約
/// - 拒む: FILE_FLAG_OVERLAPPED と、測っていない旗と権利は `Unsupported`。ハンドルが尽きれば `End`
/// - 後: 相手を待っている最初のパイプにつながった端のハンドル (共有は見ない)。開き方が合わなければ ERROR_INVALID_PARAMETER、他は [`Pipes::free`] のエラーで INVALID_HANDLE_VALUE @test(sake::guests npstate::the_default_host_matches_windows) @test(sake::guests npname::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — つながった後でハンドルが尽きるか、待っているスレッドを起こす途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, &str, Chars, (Va, AccessMask, bool, Number, Flags)) -> Result<Option<Reply>, End>)]
pub(in crate::win::kernel32) fn open(ctx: &mut Ctx<'_, '_, Kernel32>, api: &'static str, chars: Chars, (name, access, inherit, how, flags): (Va, AccessMask, bool, Number, Flags)) -> Result<Option<Reply>, End> {
    let name = match piped(ctx, api, name, chars)? {
        Ok(Some(Ok(name))) => name,
        Ok(Some(Err(error))) => return ctx.fail(error, INVALID_HANDLE_VALUE).map(Some),
        Ok(None) => return Ok(None),
        Err(reply) => return Ok(Some(reply)),
    };
    let Some(error) = opened(how.0) else { return ctx.fail(WinError::INVALID_PARAMETER, INVALID_HANDLE_VALUE).map(Some) };
    let overlapped = flags.0 & OVERLAPPED != 0;
    if flags.0 & !(MEASURED_FLAGS | OVERLAPPED) != 0 {
        return Err(unsupported(api, Kernel32Case::OtherFileAttributes));
    }
    let rights = asked(access.0).ok_or(unsupported(api, Kernel32Case::OtherAccess))?;
    match ctx.dll().pipes.free(&name, rights) {
        Ok(key) => {
            let lamp = super::later::lamp(ctx, overlapped)?;
            let process = ctx.process();
            let (dll, _, env) = ctx.parts();
            let end = dll.pipes.join(key, rights, Some(lamp)).ok_or(state("待っているパイプが無い"))?;
            super::advance(dll, env, key, (process, None))?;
            given(ctx, end, inherit, error).map(Some)
        }
        Err(error) => ctx.fail(error, INVALID_HANDLE_VALUE).map(Some),
    }
}

/// FILE_ATTRIBUTE_NORMAL。
const NORMAL: u32 = 0x80;

/// GetFileAttributes の、パイプの名前の答え (パイプの名前でなければ `None`)。
///
/// # 契約
/// - 拒む: [`piped`] の拒む名前。待っているスレッドを起こせなければ `End`
/// - 後: 相手を待っている最初のパイプにつないですぐ閉じ (サーバーの端は、相手が閉じた段階になる)、FILE_ATTRIBUTE_NORMAL。名前が無いか、待っているパイプが無ければ [`Pipes::free`] のエラー @test(sake::guests npopen::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — つないだ後で待っているスレッドを起こす途中で止まる
///
/// 篩型で絞らない: 番地はどの値でも (32 ビットの空間全体)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, &str, Va, Chars) -> Result<Option<Result<u32, WinError>>, End>)]
pub(in crate::win::kernel32) fn look(ctx: &mut Ctx<'_, '_, Kernel32>, api: &'static str, name: Va, chars: Chars) -> Result<Option<Result<u32, WinError>>, End> {
    // 読めない名前の答えは、ファイルの名前として読むときに出す。
    let name = match piped(ctx, api, name, chars)? {
        Ok(Some(Ok(name))) => name,
        Ok(Some(Err(error))) => return Ok(Some(Err(error))),
        Ok(None) | Err(_) => return Ok(None),
    };
    let process = ctx.process();
    let (dll, _, env) = ctx.parts();
    match dll.pipes.free(&name, Rights::READ_ATTRIBUTES) {
        Ok(key) => {
            let end = dll.pipes.join(key, Rights::READ_ATTRIBUTES, None).ok_or(state("待っているパイプが無い"))?;
            super::advance(dll, env, key, (process, None))?;
            super::close(dll, process, env, end)?;
            Ok(Some(Ok(NORMAL)))
        }
        Err(error) => Ok(Some(Err(error))),
    }
}

#[cfg(kani)]
mod proofs;
