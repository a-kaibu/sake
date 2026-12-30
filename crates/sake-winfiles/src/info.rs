//! 開いたファイルの情報 (kernel32 の `GetFileInformationByHandle`・`GetFileInformationByHandleEx`・`GetFileTime`・`SetFileTime`)。
//!
//! 時刻とファイルの番号は [`crate::stamps`] が実行の間だけ覚える。属性は GetFileAttributes と同じで、長さは開いたハンドルの
//! 全てで共有する長さ。成功は最後のエラーを変えず、失敗は何も書かない (guest/attrex.golden・guest/fileinfo.golden)。

pub mod layout;
#[cfg(kani)]
mod proofs;
#[cfg(test)]
mod tests;

use sake_core::end::Broken;
use sake_num::{Absent, OrAbsent as _};
use sake_kernel32_core::cases::Kernel32Case;
use sake_kernel32_core::files::attributes::Marks;
use sake_kernel32_core::handles::{FileKey, Object};
use sake_kernel32_core::sync::EndKey;
use sake_winapi::args::{DataLength, Handle, Number};
use sake_winapi::error::WinError;
use sake_winapi::guest::Va;
use sake_winapi::step::{Answer, Halt};

use self::layout::{LINKS, Listing, PipeListing, bytes_of, directory_bits, file_bits, handle_information, pipe_information};
use sake_host::FoldedPath;
use crate::seek::{Seeking, Target, target};
use crate::stamps::{Wish, Wishes};

/// FILE_INFO_BY_HANDLE_CLASS の FileNameInfo。
const FILE_NAME_INFO: u32 = 2;

/// FILE_NAME_INFO の大きさ (長さの欄と、名前の初めの 1 単位、揃え)。
const FILE_NAME_INFO_SIZE: u32 = 8;

const TRUE: u32 = 1;
const FALSE: u32 = 0;

/// 情報の関数の触る所。
pub trait Informing: Seeking {
    /// 名前の覚えている属性。
    fn marks(&mut self, path: &FoldedPath) -> Option<Marks>;

    /// 今のファイルの時刻 (FILETIME)。
    fn now(&mut self) -> u64;

    /// 名前の数 (ホストが答えなければ `None`)。
    ///
    /// # Errors
    /// 記憶域の失敗。
    fn links(&mut self, path: &FoldedPath) -> Result<Option<u32>, Halt>;

    /// ディレクトリの変化を待つ者がいるか。
    fn watched(&self) -> bool;

    /// パイプの端のファイルの番号。開いていなければ `None`。
    fn pipe_number(&self, end: EndKey) -> Option<u64>;
}

/// 開いているファイルの情報。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Opened {
    /// BY_HANDLE_FILE_INFORMATION の欄。
    pub fields: [u32; 13],
    /// 作った・触れた・書いた時刻。
    pub times: [u64; 3],
}

const fn broken(what: &'static str) -> Halt {
    Halt::Broken(Broken::State(what))
}

fn refused(case: Kernel32Case) -> Halt {
    Halt::Refused(case.into())
}

/// SetFileTime に渡した時刻 `time` の求め。
///
/// # 契約
/// - 拒む: 全てのビットが立つ値を除く負の値 (Windows で測っていない) は `UnmeasuredFileTime`
/// - 後: 0 は何もしない、全てのビットが立つ値は動かさない、他はその時刻にする @kani(file_time_wishes) @test(sake::guests timekeep::the_default_host_matches_windows)
///
/// # Errors
/// 測っていない負の値。
#[flux_rs::spec(fn(u64) -> Result<Wish, Kernel32Case>)]
pub const fn wish(time: u64) -> Result<Wish, Kernel32Case> {
    match time {
        0 => Ok(Wish::Leave),
        u64::MAX => Ok(Wish::Pin),
        _ if time > i64::MAX.cast_unsigned() => Err(Kernel32Case::UnmeasuredFileTime),
        _ => Ok(Wish::Set(time)),
    }
}

/// ハンドル `handle` の指すファイルの情報。`no_device` は NUL に無い情報を聞かれた関数の答える誤り。ファイルとパイプの端なら
/// その情報 (パイプの時刻は 0)、他の種類と無効なハンドルは ERROR_INVALID_HANDLE。
///
/// # Errors
/// [`target`] の拒むハンドル、記憶域の失敗。
pub fn opened(state: &mut dyn Informing, handle: Handle, no_device: WinError) -> Result<Result<Opened, WinError>, Halt> {
    if let Some(Object::Directory(key)) = state.object(handle) {
        return opened_directory(state, key).map(Ok);
    }
    let key = match target(state, handle)? {
        Target::File(key) => key,
        Target::Pipe(end) => {
            let len = match state.pipe_extent(end).ok_or(broken("ハンドルの指すパイプが無い"))? {
                (_, Ok(len)) => len,
                (_, Err(error)) => return Ok(Err(error)),
            };
            let number = state.pipe_number(end).ok_or(broken("ハンドルの指すパイプが無い"))?;
            return Ok(Ok(Opened { fields: pipe_information(PipeListing { len, number }), times: [0; 3] }));
        }
        Target::Null => return Ok(Err(no_device)),
        Target::Fail(error) => return Ok(Err(error)),
    };
    let files = state.files();
    let path = files.path(key).ok_or(broken("ハンドルの指すファイルが無い"))?.clone();
    let len = files.length(key).ok_or(broken("ファイルの長さが無い"))?;
    let attributes = file_bits(state.marks(&path));
    let now = state.now();
    let stamp = state.files().stamp(&path, now);
    // ディレクトリの名前の数は 1 (guest/fileinfo.golden)。
    let links = state.links(&path)?.absent(Absent::Declined, LINKS);
    Ok(Ok(Opened { fields: handle_information(Listing { attributes, stamp, len, links }), times: [stamp.created, stamp.accessed, stamp.written] }))
}

/// 開いたディレクトリ `key` の情報。長さは 0、名前の数は 1。
fn opened_directory(state: &mut dyn Informing, key: FileKey) -> Result<Opened, Halt> {
    let path = state.files().directory(key).ok_or(broken("ハンドルの指すディレクトリが無い"))?.path().clone();
    let marks = state.marks(&path);
    let now = state.now();
    let stamp = state.files().stamp(&path, now);
    Ok(Opened { fields: handle_information(Listing { attributes: directory_bits(marks), stamp, len: 0, links: LINKS }), times: [stamp.created, stamp.accessed, stamp.written] })
}

/// `GetFileInformationByHandle`。52 バイトの情報を書いて TRUE。標準の出力とエラーは、受け取る側のあるパイプ (GetFileType と同じ)。
/// NUL は ERROR_INVALID_FUNCTION。
///
/// # Errors
/// [`target`] の拒むハンドル、指し先の書き込みの失敗。
pub fn get_file_information_by_handle(state: &mut dyn Informing, (handle, out): (Handle, Va)) -> Result<Answer, Halt> {
    let fields = if matches!(state.object(handle), Some(Object::ConsoleOutput(_))) {
        pipe_information(PipeListing { len: 0, number: 0 })
    } else {
        match opened(state, handle, WinError::INVALID_FUNCTION)? {
            Ok(opened) => opened.fields,
            Err(error) => return Ok(Answer::fail(error, FALSE)),
        }
    };
    state.guest().write(out, &bytes_of(&fields))?;
    Ok(Answer::new(TRUE))
}

/// `GetFileTime`。NULL でない指し先に作った・触れた・書いた時刻を書いて TRUE。NUL は ERROR_INVALID_PARAMETER。
///
/// # Errors
/// [`target`] の拒むハンドル、指し先の書き込みの失敗。
pub fn get_file_time(state: &mut dyn Informing, (handle, created, accessed, written): (Handle, Va, Va, Va)) -> Result<Answer, Halt> {
    let times = match opened(state, handle, WinError::INVALID_PARAMETER)? {
        Ok(opened) => opened.times,
        Err(error) => return Ok(Answer::fail(error, FALSE)),
    };
    for (at, time) in [created, accessed, written].into_iter().zip(times) {
        if at.get() != 0 {
            state.guest().write(at, &time.to_le_bytes())?;
        }
    }
    Ok(Answer::new(TRUE))
}

/// `SetFileTime(ハンドル, 作った時刻, 触れた時刻, 書いた時刻)`。属性を変えられるように開いたファイルなら NULL でも 0 でもない
/// 時刻を決めて TRUE。決めた触れた時刻と書いた時刻は、そのハンドルで書いても動かない。属性を変えられないハンドルは
/// ERROR_ACCESS_DENIED。
///
/// # Errors
/// [`target`] と [`wish`] の拒むもの、パイプの端と NUL、ディレクトリの変化の通知があること (伝わる変化を測っていない)。
pub fn set_file_time(state: &mut dyn Informing, (handle, created, accessed, written): (Handle, Va, Va, Va)) -> Result<Answer, Halt> {
    let mut asked = [Wish::Leave; 3];
    for (wanted, at) in asked.iter_mut().zip([created, accessed, written]) {
        if at.get() != 0 {
            let mut time = [0; 8];
            state.guest().read_into(at, &mut time)?;
            *wanted = wish(u64::from_le_bytes(time)).map_err(refused)?;
        }
    }
    let [created, accessed, written] = asked;
    let wishes = Wishes { created, accessed, written };
    if let Some(Object::Directory(key)) = state.object(handle) {
        if !state.files().directory(key).ok_or(broken("ハンドルの指すディレクトリが無い"))?.stampable() {
            return Ok(Answer::fail(WinError::ACCESS_DENIED, FALSE));
        }
        unwatched(state)?;
        let now = state.now();
        state.files().set_directory_times(key, wishes, now);
        return Ok(Answer::new(TRUE));
    }
    let key = match target(state, handle)? {
        Target::File(key) => key,
        Target::Pipe(_) | Target::Null => return Err(refused(Kernel32Case::SetTimeOtherHandle)),
        Target::Fail(error) => return Ok(Answer::fail(error, FALSE)),
    };
    if !state.files().get(key).ok_or(broken("ハンドルの指すファイルが無い"))?.stampable() {
        return Ok(Answer::fail(WinError::ACCESS_DENIED, FALSE));
    }
    unwatched(state)?;
    let now = state.now();
    state.files().set_times(key, wishes, now);
    Ok(Answer::new(TRUE))
}

fn unwatched(state: &dyn Informing) -> Result<(), Halt> {
    if state.watched() { Err(refused(Kernel32Case::SetTimeWatched)) } else { Ok(()) }
}

/// `GetFileInformationByHandleEx` の FileNameInfo (パイプの名前)。C のランタイムや Rust の標準ライブラリは、標準の流れが端末の
/// パイプ (msys・cygwin) かを名前で調べる。パイプの端と標準出力と標準エラーは、名前の長さ 0 を書いて TRUE (名前の無いパイプ、
/// guest/pipename.golden)。
///
/// # Errors
/// 他の情報の種類、ファイルと NUL、FILE_NAME_INFO より小さい入れ物。
pub fn get_file_information_by_handle_ex(state: &mut dyn Informing, (handle, class, out, size): (Handle, Number, Va, DataLength)) -> Result<Answer, Halt> {
    if class.0 != FILE_NAME_INFO || size.0 < FILE_NAME_INFO_SIZE {
        return Err(refused(Kernel32Case::FileInformationClass));
    }
    if !matches!(state.object(handle), Some(Object::ConsoleOutput(_))) {
        match target(state, handle)? {
            Target::Pipe(_) => {}
            Target::File(_) | Target::Null => return Err(refused(Kernel32Case::FileInformationClass)),
            Target::Fail(error) => return Ok(Answer::fail(error, FALSE)),
        }
    }
    state.guest().write(out, &0_u32.to_le_bytes())?;
    Ok(Answer::new(TRUE))
}
