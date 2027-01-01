//! ファイルの版の情報 (`GetFileVersionInfoSizeA`・`GetFileVersionInfoA` と W 版)。
//!
//! 全て Windows 実機 (guest/krkrpaths.golden・guest/verother.golden) で測った。版の情報は実行ファイルの VERSIONINFO の資源
//! (`VS_VERSIONINFO` の木)。実行ファイル自身のものはイメージから、他のファイルのものは全体を読んで取り出す ([`otherfile`])。
//! - GetFileVersionInfoSizeA: 資源の長さ len の 2 倍 + 4 を返し、ハンドルの出力に 0 を書いて最後のエラーを 0 にする。
//!   無いファイルは 0 を返し、ハンドルの出力に 0、最後のエラーは ERROR_FILE_NOT_FOUND。
//! - GetFileVersionInfoA: 入れ物の先頭へ資源をそのまま写し、len の位置へ印 "FE2X" を書いて残りは触らない。
//!   最後のエラーは 0。資源より小さい入れ物は何も書かずに FALSE と ERROR_INSUFFICIENT_BUFFER。

pub mod otherfile;
#[cfg(test)]
mod tests;

use core::marker::PhantomData;

use sake_host::FoldedPath;
use sake_winapi::encoding::{Encoding, Form};
use sake_num::{Clamped as _, host_len};
use sake_pe::Resources;
use sake_save::Save;
use sake_winapi::args::{Capacity, Reserved};
use sake_winapi::error::WinError;
use sake_winapi::guest::Va;
use sake_winapi::portable::PortableArgs;
use sake_winapi::step::{Answer, Halt, Operation, Step, refuse_fault};
use sake_winfiles::directories::Directories;
use sake_winfiles::path::reading::read_path;
use sake_winfiles::whole::{ReadWhole, Unread, Writers};

use crate::answers::{full_size, measured_short};
use crate::places::Base;
use crate::tree::node_len;
use crate::{SIGNATURE, VersionCase};

/// 版の情報の資源の種類 (RT_VERSION)。
const RT_VERSION: u16 = 16;

/// 資源の無い実行ファイルのエラー (guest/verother.golden の bare.*、guest/oncefolderx.golden の version.size)。
const NO_RESOURCES: WinError = WinError::RESOURCE_TYPE_NOT_FOUND;

/// 関数の借りる状態。
pub struct Files<'a> {
    /// 呼んだプロセスのメモリと、名前を読む今のディレクトリ。
    pub names: &'a mut dyn Directories,
    /// 動いている実行ファイル自身。
    pub own: Own,
}

/// 動いている実行ファイル自身。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Own {
    /// ファイルの道筋。
    pub file: FoldedPath,
    /// 版の情報の資源。
    pub info: OwnInfo,
}

/// 動いている実行ファイル自身の、版の情報の資源の在りか。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum OwnInfo {
    /// 資源が一つも無い。
    Bare,
    /// 版の情報が一つの言語の一つでない。
    Several,
    /// 番地と長さ。
    At(Va, u32),
}

impl OwnInfo {
    /// 番地 `image` に在るイメージの資源 `resources` の、版の情報の資源の在りか。
    #[must_use]
    pub fn of(image: Va, resources: Option<&Resources>) -> OwnInfo {
        let Some(resources) = resources else { return OwnInfo::Bare };
        match resources.only(RT_VERSION) {
            Some(data) => OwnInfo::At(Va::new(Base(image.get()).plus(data.rva)), data.size),
            None => OwnInfo::Several,
        }
    }
}

/// ファイルを読み終えた後にする問い合わせ。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub enum Query {
    /// 大きさ (GetFileVersionInfoSizeA・W)。
    Size,
    /// 中身 (GetFileVersionInfoA・W)。
    Info {
        /// 名前の文字。
        chars: Encoding,
        /// 入れ物の大きさ。
        size: u32,
        /// 入れ物。
        data: Va,
    },
}

/// 版の情報の資源か、見つからない理由。
type Found = Result<Vec<u8>, WinError>;

fn refused(case: VersionCase) -> Halt {
    Halt::Refused(case.into())
}

/// 版の情報の資源 `bytes` の長さを確かめる。
fn checked(bytes: Vec<u8>) -> Result<Vec<u8>, Halt> {
    if bytes.len() > usize::from(u16::MAX) {
        return Err(refused(VersionCase::VersionInfoTooLarge));
    }
    if node_len(&bytes) != Some(bytes.len()) {
        return Err(refused(VersionCase::VersionSizeMismatch));
    }
    Ok(bytes)
}

/// 動いている実行ファイル自身の版の情報。
fn own_info(files: &mut Files<'_>) -> Result<Found, Halt> {
    let (at, size) = match files.own.info {
        OwnInfo::Bare => return Ok(Err(NO_RESOURCES)),
        OwnInfo::Several => return Err(refused(VersionCase::NotOneLanguage)),
        OwnInfo::At(at, size) => (at, size),
    };
    if size > u32::from(u16::MAX) {
        return Err(refused(VersionCase::VersionInfoTooLarge));
    }
    let mut bytes = vec![0; host_len(size)];
    refuse_fault(files.names.guest().read_into(at, &mut bytes), VersionCase::UnreadableVersionInfo)?;
    checked(bytes).map(Ok)
}

/// 版の情報の資源か見つからない理由 `info` で、問い合わせ `query` に答える。
fn answer(files: &mut Files<'_>, info: Found, query: Query) -> Result<Answer, Halt> {
    let mut bytes = match info {
        Ok(bytes) => bytes,
        Err(error) => return Ok(Answer::fail(error, 0)),
    };
    let len = u32::clamped(bytes.len());
    let Query::Info { chars, size, data } = query else {
        return Ok(Answer::fail(WinError::SUCCESS, full_size(len)));
    };
    if size < len {
        // 64 バイトの入れ物への GetFileVersionInfoA は何も書かずに失敗する (guest/krkrpaths.golden の small) が、
        // 資源の長さ - 1 の入れ物への GetFileVersionInfoW は成功して木を縮める (Windows 実機 808、docs/measured/version.md)。
        // 縮め方の規則は測りきっていないので、測った 64 バイト以下の A 版の他は止める。
        if measured_short(chars == Encoding::Ansi, size) {
            return Ok(Answer::fail(WinError::INSUFFICIENT_BUFFER, 0));
        }
        return Err(refused(VersionCase::TruncatingBuffer));
    }
    if size != full_size(len) {
        return Err(refused(VersionCase::BufferSizeMismatch));
    }
    bytes.extend_from_slice(&SIGNATURE);
    refuse_fault(files.names.guest().write(data, &bytes), VersionCase::UnwritableBuffer)?;
    Ok(Answer::fail(WinError::SUCCESS, 1))
}

/// 名前 `name` (`chars` の文字) のファイルを探す。動いている実行ファイル自身 (大文字と小文字を区別しない) ならすぐに答え、他のファイルは読む。
/// `handle` が NULL でなければ、答えの前に 0 を書く。
fn look(files: &mut Files<'_>, (chars, name, handle): (Encoding, Va, Va), query: Query) -> Result<Step<ReadWhole, Query>, Halt> {
    let Ok((path, _)) = read_path(files.names, name, chars)? else { return Err(refused(VersionCase::InvalidName)) };
    // NULL のハンドルの出力は書かずに同じ答え (guest/krkrpaths.golden の null_handle.*、guest/verw.golden の own_null)。
    let found = if path.folded() == files.own.file { Some(own_info(files)?) } else { None };
    if handle.get() != 0 {
        refuse_fault(files.names.guest().write(handle, &0u32.to_le_bytes()), VersionCase::UnwritableHandleOut)?;
    }
    match found {
        Some(info) => answer(files, info, query).map(Step::Done),
        None => Ok(Step::Ask(ReadWhole { path, writers: Writers::Allowed }, query)),
    }
}

/// 読んだファイルの中身 `read` で、問い合わせ `query` に答える。
fn read(files: &mut Files<'_>, query: Query, read: Result<Vec<u8>, Unread>) -> Result<Step<ReadWhole, Query>, Halt> {
    let info = match read {
        Ok(file) => otherfile::info_of(&file)?,
        Err(Unread::Missing) => Err(WinError::FILE_NOT_FOUND),
        Err(Unread::Empty) => Err(otherfile::EMPTY),
        Err(Unread::NoDirectory | Unread::Unopenable | Unread::Shared | Unread::TooLarge | Unread::NoResources | Unread::Changed) => {
            return Err(refused(VersionCase::UnopenableFile));
        }
    };
    answer(files, info, query).map(Step::Done)
}

/// ファイルの版の情報への問い方。
pub trait Question {
    /// 関数の引数。
    type Args: PortableArgs;

    /// `chars` の文字の版の引数 `args` の、名前、ハンドルの出力 (無ければ NULL)、問い合わせ。
    fn asked(chars: Encoding, args: Self::Args) -> (Va, Va, Query);
}

/// 入れ物の大きさを問う (`GetFileVersionInfoSizeA`・`GetFileVersionInfoSizeW`)。
#[derive(Clone, Copy, Debug)]
pub struct Size;

impl Question for Size {
    type Args = (Va, Va);

    fn asked(_: Encoding, (name, handle): (Va, Va)) -> (Va, Va, Query) {
        (name, handle, Query::Size)
    }
}

/// 中身を問う (`GetFileVersionInfoA`・`GetFileVersionInfoW`)。
#[derive(Clone, Copy, Debug)]
pub struct Info;

impl Question for Info {
    type Args = (Va, Reserved, Capacity, Va);

    fn asked(chars: Encoding, (name, _, size, data): (Va, Reserved, Capacity, Va)) -> (Va, Va, Query) {
        (name, Va::new(0), Query::Info { chars, size: size.0, data })
    }
}

/// `F` の文字の名前のファイルに、版の情報を `Q` の問い方で問う関数。
#[derive(Clone, Copy, Debug)]
pub struct Ask<F, Q>(PhantomData<(F, Q)>);

impl<F: Form, Q: Question> Operation for Ask<F, Q> {
    type State<'a> = Files<'a>;
    type Args = Q::Args;
    type Ask = ReadWhole;
    type Next = Query;

    fn start(mut files: Files<'_>, args: Q::Args) -> Result<Step<ReadWhole, Query>, Halt> {
        let (name, handle, query) = Q::asked(F::ENCODING, args);
        look(&mut files, (F::ENCODING, name, handle), query)
    }

    fn resume(mut files: Files<'_>, query: Query, reply: Result<Vec<u8>, Unread>) -> Result<Step<ReadWhole, Query>, Halt> {
        read(&mut files, query, reply)
    }
}
