//! 読み込みと解放の関数。

use core::marker::PhantomData;

use sake_kernel32_core::cases::Kernel32Case;
use sake_kernel32_core::ledger::names::module_stem;
use sake_kernel32_core::modules::names::owned;
use sake_kernel32_core::ledger::naming::system32_file;
use sake_kernel32_core::ledger::routes::{measured_flags, route_of};
use sake_text::Wide;
use sake_winapi::args::{ExitNumber, Flags, Handle, Hinstance};
use sake_winapi::error::WinError;
use sake_winapi::encoding::Encoding;
use sake_winapi::guest::{Short, Va};
use sake_winapi::portable::PortableArgs;
use sake_winapi::step::{Answer, Halt, Operation, Step};
use sake_winfiles::path::reading::read_path;
use sake_winfiles::whole::Writers;

use super::{Errand, Loading, Next, Reply, Turn, datafile, done, fetch::{self, Search}, proceed, refused, tables, tell};
use crate::known::known;
use crate::spelling::{inside, shown, split_file};
use sake_kernel32_core::library_search::{Asked, From, asked};

/// LOAD_LIBRARY_AS_DATAFILE
const LOAD_LIBRARY_AS_DATAFILE: u32 = 0x2;

/// LOAD_LIBRARY_AS_DATAFILE_EXCLUSIVE
const LOAD_LIBRARY_AS_DATAFILE_EXCLUSIVE: u32 = 0x40;

/// LOAD_WITH_ALTERED_SEARCH_PATH
const LOAD_WITH_ALTERED_SEARCH_PATH: u32 = 0x8;

/// 名前の長さの上限 (MAX_PATH、0 を含まない)。
const MAX_NAME: usize = 260;

/// 読み込みか解放の関数の、引数から初めの一手まで。続きはどの関数も [`proceed`]。
pub trait Request {
    /// 引数。
    type Args: PortableArgs;

    /// 初めの一手。
    ///
    /// # Errors
    ///
    /// 名前に触れられないか、扱わない使い方なら止まる。
    fn request(loads: &mut dyn Loading, args: Self::Args) -> Result<Step<Errand, Next>, Halt>;
}

/// 関数 `R` の処理。
#[derive(Debug)]
pub struct Loads<R>(PhantomData<R>);

impl<R: Request> Operation for Loads<R> {
    type Args = R::Args;
    type State<'a> = &'a mut dyn Loading;
    type Ask = Errand;
    type Next = Next;

    fn start(loads: &mut dyn Loading, args: R::Args) -> Result<Step<Errand, Next>, Halt> {
        R::request(loads, args)
    }

    fn resume(loads: &mut dyn Loading, next: Next, reply: Reply) -> Result<Step<Errand, Next>, Halt> {
        proceed(loads, next, reply)
    }
}

/// `LoadLibraryA(名前)`。
#[derive(Debug)]
pub struct LoadLibraryA;

impl Request for LoadLibraryA {
    type Args = (Va,);

    fn request(loads: &mut dyn Loading, (name,): (Va,)) -> Turn {
        load(loads, (name, Encoding::Ansi), From::Standard)
    }
}

/// `LoadLibraryW(名前)`。
#[derive(Debug)]
pub struct LoadLibraryW;

impl Request for LoadLibraryW {
    type Args = (Va,);

    fn request(loads: &mut dyn Loading, (name,): (Va,)) -> Turn {
        load(loads, (name, Encoding::Wide), From::Standard)
    }
}

/// `LoadLibraryExA(名前, 予約, 旗)`。旗 0 は `LoadLibraryA` と同じ。LOAD_LIBRARY_AS_DATAFILE はファイルをデータとして置く (guest/datafile.golden)。
#[derive(Debug)]
pub struct LoadLibraryExA;

impl Request for LoadLibraryExA {
    type Args = (Va, Handle, Flags);

    fn request(loads: &mut dyn Loading, (name, file, flags): (Va, Handle, Flags)) -> Turn {
        if file.0 != 0 {
            return Err(refused(Kernel32Case::NonzeroReservedArg));
        }
        match flags.0 {
            0 => load(loads, (name, Encoding::Ansi), From::Standard),
            LOAD_WITH_ALTERED_SEARCH_PATH => load(loads, (name, Encoding::Ansi), From::Altered),
            LOAD_LIBRARY_AS_DATAFILE => {
                let text = read_text(loads, name, Encoding::Ansi)?;
                datafile::open(loads, &text, (name, Encoding::Ansi), Writers::Allowed)
            }
            other => {
                let text = read_text(loads, name, Encoding::Ansi)?;
                searched(loads, &text, (name, Encoding::Ansi), other)
            }
        }
    }
}

/// `LoadLibraryExW(名前, 予約, 旗)`。名前だけなら、測った API の集まりの名前と行き先 (guest/loadexw.golden) だけを扱う。
#[derive(Debug)]
pub struct LoadLibraryExW;

impl Request for LoadLibraryExW {
    type Args = (Va, Handle, Flags);

    fn request(loads: &mut dyn Loading, (name, file, flags): (Va, Handle, Flags)) -> Turn {
        if file.0 != 0 {
            return Err(refused(Kernel32Case::NonzeroReservedArg));
        }
        let text = read_text(loads, name, Encoding::Wide)?;
        if text.contains(['\\', '/']) {
            return match flags.0 {
                0 => load(loads, (name, Encoding::Wide), From::Standard),
                LOAD_WITH_ALTERED_SEARCH_PATH => load(loads, (name, Encoding::Wide), From::Altered),
                LOAD_LIBRARY_AS_DATAFILE => datafile::open(loads, &text, (name, Encoding::Wide), Writers::Allowed),
                LOAD_LIBRARY_AS_DATAFILE_EXCLUSIVE => datafile::open(loads, &text, (name, Encoding::Wide), Writers::Refused),
                other => searched(loads, &text, (name, Encoding::Wide), other),
            };
        }
        if !measured_flags(flags.0) {
            return searched(loads, &text, (name, Encoding::Wide), flags.0);
        }
        let wanted = owned(&text);
        let stem = module_stem(&wanted);
        if let Some(route) = route_of(stem) {
            return tables::routed(loads, route, text);
        }
        if stem.starts_with("api-ms-") || stem.starts_with("ext-ms-") {
            return Err(refused(Kernel32Case::ApisetUnmeasured));
        }
        if let Some(turn) = guest_module(loads, &wanted)? {
            return Ok(turn);
        }
        if loads.served(stem) || known(&wanted) && !loads.runtime(&wanted) {
            return Err(refused(Kernel32Case::LoadExUnmeasuredModule));
        }
        tables::missing(&wanted)
    }
}

/// `FreeLibrary(ハンドル)`。実行ファイルは何もせずに TRUE、どのモジュールでもなければ FALSE と ERROR_MOD_NOT_FOUND。
#[derive(Debug)]
pub struct FreeLibrary;

impl Request for FreeLibrary {
    type Args = (Hinstance,);

    fn request(loads: &mut dyn Loading, (handle,): (Hinstance,)) -> Turn {
        tell::free(loads, handle)
    }
}

/// `FreeLibraryAndExitThread(ハンドル, 終了コード)`: 読み込んだモジュールなら一つ放してから、スレッドを終える (UCRT の `_endthreadex`)。
#[derive(Debug)]
pub struct FreeLibraryAndExitThread;

impl Request for FreeLibraryAndExitThread {
    type Args = (Hinstance, ExitNumber);

    fn request(loads: &mut dyn Loading, (handle, code): (Hinstance, ExitNumber)) -> Turn {
        tell::free_last(loads, handle, code.0)
    }
}

/// 0 で終わる名前のバイトを読む。NULL・260 文字を超える名前・ASCII でない UTF-16 の名前は扱わない。A 版は 128 バイトまで確保しない。
pub(crate) fn read_name(loads: &mut dyn Loading, name: Va, chars: Encoding) -> Result<Short<u8>, Halt> {
    if name.get() == 0 {
        return Err(refused(Kernel32Case::NullName));
    }
    let limit = MAX_NAME.saturating_add(1);
    match chars {
        Encoding::Ansi => loads.guest().short_c_string(name, limit)?.ok_or(refused(Kernel32Case::NameOver260Bytes)),
        Encoding::Wide => {
            let units = loads.guest().wide_string(name, limit)?.ok_or(refused(Kernel32Case::NameOver260Chars))?;
            Wide::new(units).ascii().map(Short::from_vec).ok_or(refused(Kernel32Case::NonAsciiName))
        }
    }
}

/// [`read_name`] で読んだ名前の文字列。ASCII でなければ扱わない。
pub(crate) fn plain(name: &[u8]) -> Result<&str, Halt> {
    core::str::from_utf8(name).ok().filter(|text| text.is_ascii()).ok_or(refused(Kernel32Case::NonAsciiName))
}

/// 0 で終わる名前を読む。拒む名前は [`read_name`] と [`plain`] のもの。
pub(crate) fn read_text(loads: &mut dyn Loading, name: Va, chars: Encoding) -> Result<String, Halt> {
    let bytes = read_name(loads, name, chars)?;
    plain(&bytes).map(str::to_owned)
}

/// 名前 `text` を LOAD_LIBRARY_SEARCH_* の旗で読み込む。[`asked`] の受け付けない組は ERROR_INVALID_PARAMETER。他の旗と、
/// [`asked`] の受け付けるパスの無い名前とシステムのディレクトリの中の名前は扱わない。
fn searched(loads: &mut dyn Loading, text: &str, (name, chars): (Va, Encoding), flags: u32) -> Turn {
    let path = text.contains(['\\', '/']) && system32_file(text).is_none();
    match asked(flags, text) {
        Some(Asked::Invalid) => done(Answer::fail(WinError::INVALID_PARAMETER, 0)),
        Some(Asked::From(from)) if path => load(loads, (name, chars), from),
        Some(Asked::From(_)) | None => Err(refused(Kernel32Case::OtherLoadFlags)),
    }
}

/// 名前 `name` の DLL を読み込む。`from` は依存の DLL を探す所。
fn load(loads: &mut dyn Loading, (name, chars): (Va, Encoding), from: From) -> Turn {
    let text = read_text(loads, name, chars)?;
    if text.contains(['\\', '/']) {
        let Some(file) = system32_file(&text) else { return at_path(loads, (name, chars), from) };
        let wanted = owned(file);
        return tables::full_name(loads, (module_stem(&wanted), &wanted), &text);
    }
    let wanted = owned(&text);
    match guest_module(loads, &wanted)? {
        Some(turn) => Ok(turn),
        None => tables::bare(loads, (module_stem(&wanted), &wanted), text),
    }
}

/// 読み込んだゲストの DLL か、実行ファイルか、実行ファイルと同じ所の DLL の名前なら、その一手。
fn guest_module(loads: &dyn Loading, wanted: &str) -> Result<Option<Step<Errand, Next>>, Halt> {
    if loads.placed(wanted).is_some() {
        return Ok(Some(Step::Ask(Errand::Enter, Next::Again(wanted.to_owned()))));
    }
    let exe = loads.exe();
    if exe.file.eq_ignore_ascii_case(wanted) {
        return Ok(Some(Step::Done(Answer::new(exe.base.0))));
    }
    if !loads.beside_exe(wanted) {
        return Ok(None);
    }
    if exe.unsearched {
        return Err(refused(Kernel32Case::ExeDirUnsearched));
    }
    // 表の DLL でもあるランタイムは、Windows で一緒に読み込まれる DLL の初期化が残す値を最後のエラーに書く。
    let stem = module_stem(wanted);
    let left = if loads.table_runtime(wanted) { loads.ledger().after(loads.deeds()).left_by_load(stem, loads.left_rule(stem)).map_err(refused)? } else { None };
    Ok(Some(Step::Ask(Errand::Enter, Next::Seek(fetch::named(wanted.to_owned(), left)))))
}

/// パスを含む名前 `name` のゲストの DLL を読み込む。同じファイルを読み込んであれば数を一つ増やす。
fn at_path(loads: &mut dyn Loading, (name, chars): (Va, Encoding), from: From) -> Turn {
    let path = match read_path(loads, name, chars)? {
        Ok((path, _)) => path,
        Err(error) => return done(Answer::fail(error, 0)),
    };
    let (dir, file) = split_file(&path).ok_or(refused(Kernel32Case::NonAsciiName))?;
    let path = inside(&dir, &file);
    let full = shown(&path).ok_or(refused(Kernel32Case::NonAsciiName))?;
    let wanted = file.to_ascii_lowercase();
    let next = match loads.placed(&wanted) {
        Some(loaded) if !loaded.path.eq_ignore_ascii_case(&full) => return Err(refused(Kernel32Case::SameNameOtherFile)),
        Some(_) => Next::Again(wanted),
        None => {
            let search = match from {
                From::Standard => Search::Standard,
                From::Altered => Search::Altered(dir),
                From::Flagged { dll_dir, exe_dir } => Search::Flagged { dll_dir: dll_dir.then_some(dir), exe_dir },
                From::Conflicting => Search::Conflicting,
            };
            Next::Open(fetch::at_path(wanted, path, search))
        }
    };
    Ok(Step::Ask(Errand::Enter, next))
}
