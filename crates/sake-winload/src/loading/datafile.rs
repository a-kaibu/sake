//! データとして読み込むモジュール (LOAD_LIBRARY_AS_DATAFILE・LOAD_LIBRARY_AS_DATAFILE_EXCLUSIVE)。Windows 実機 (guest/datafile.golden) は
//! ファイルの中身をそのまま写像にして、基底に印を足したハンドルを返す。呼ぶ度に別の写像になり、モジュールの名前では引けない。
//! EXCLUSIVE は読み込んでいる間、他の書き込みの開き方を断る。

use sake_host::FoldedPath;
use sake_kernel32_core::cases::Kernel32Case;
use sake_kernel32_core::datafile::handle;
use sake_pe::{Resources, datafile_resources};
use sake_save::Save;
use sake_winapi::args::Hinstance;
use sake_winapi::encoding::Encoding;
use sake_winapi::error::WinError;
use sake_winapi::guest::Va;
use sake_winapi::step::{Answer, Halt, Step};
use sake_winfiles::path::reading::read_path;
use sake_winfiles::whole::{ReadWhole, Unread, Writers};

use super::{Errand, Loading, Next, Turn, done, refused};

/// 読んでいるデータファイル。
#[derive(Clone, Debug, PartialEq, Eq, Save)]
pub struct Opened {
    /// 道筋。
    path: FoldedPath,
    /// 他の書き込みの開き方を断るか。
    exclusive: bool,
}

/// 読み終えたデータファイル。
#[derive(Debug)]
pub struct DataFile {
    /// 道筋。
    pub path: FoldedPath,
    /// 中身。
    pub bytes: Vec<u8>,
    /// 資源 (在りかはファイルの中の位置)。
    pub resources: Option<Resources>,
    /// 放すまで、他の書き込みの開き方を断るか。
    pub exclusive: bool,
}

/// 番地 `name` の名前 `text` のファイルを読み始める。区切りの無い名前は DLL を探す所を順に探すので、無いことを一つのパスでは決められない。
pub(super) fn open(loads: &mut dyn Loading, text: &str, (name, chars): (Va, Encoding), writers: Writers) -> Turn {
    if !text.contains(['\\', '/']) {
        return Err(refused(Kernel32Case::DatafileWithoutPath));
    }
    let path = match read_path(loads, name, chars)? {
        Ok((path, _)) => path,
        Err(error) => return done(Answer::fail(error, 0)),
    };
    let opened = Opened { path: path.folded(), exclusive: writers == Writers::Refused };
    Ok(Step::Ask(Errand::Read(ReadWhole { path, writers }), Next::DataFile(opened)))
}

/// データファイルを読み終えた。置いて、印つきの基底と最後のエラー 0 で答える。無いファイル (無いディレクトリの中も) は NULL と
/// ERROR_FILE_NOT_FOUND。
pub(super) fn arrived(loads: &mut dyn Loading, Opened { path, exclusive }: Opened, read: Result<Vec<u8>, Unread>) -> Turn {
    let bytes = match read {
        Ok(bytes) => bytes,
        Err(Unread::Missing | Unread::NoDirectory) => return done(Answer::fail(WinError::FILE_NOT_FOUND, 0)),
        Err(Unread::Empty) => return Err(refused(Kernel32Case::DatafileNotImage)),
        Err(Unread::Unopenable | Unread::Shared | Unread::TooLarge | Unread::NoResources | Unread::Changed) => return Err(refused(Kernel32Case::DatafileUnopenable)),
    };
    let resources = datafile_resources(&bytes).map_err(|_| refused(Kernel32Case::DatafileNotImage))?;
    let base = loads.hold_data(DataFile { path, bytes, resources, exclusive })?.ok_or(refused(Kernel32Case::DatafileUnopenable))?;
    done(Answer::fail(WinError::SUCCESS, handle(base)))
}

/// 基底 `base` のデータファイルを放す。放した後のハンドルは FALSE と ERROR_BAD_EXE_FORMAT。
///
/// # Errors
///
/// 見え方を外せなければ止まる。
pub(super) fn free(loads: &mut dyn Loading, base: Hinstance) -> Result<Answer, Halt> {
    Ok(if loads.drop_data(base)? { Answer::new(1) } else { Answer::fail(WinError::BAD_EXE_FORMAT, 0) })
}
