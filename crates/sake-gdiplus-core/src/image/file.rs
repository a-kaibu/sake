//! `GdipLoadImageFromFile(ICM)` と `GdipCreateBitmapFromFile(ICM)`。測った出力は guest/gdipfile.golden。
//!
//! 読み方と画素の持ち直し方は流れから読む関数と同じ ([`sake_gdiplus_rules::loaded`])。
//! - 読むためだけに開き、ほかの読み手だけを許す。絵を捨てる (写しも全て捨てる) まで開いたままにする。
//! - 失敗は GdipLoadImageFromFile なら OutOfMemory、GdipCreateBitmapFromFile なら InvalidParameter で、出力先に NULL を書く。
//!
//! 中身は開いたときに全て読む。開いている間は書き手がいないので、Windows が後から読む中身と同じ。

use sake_core::end::Broken;
use sake_gdiplus_rules::brush::Image;
use sake_gdiplus_rules::loaded::Loaded;
use sake_gdiplus_rules::status::Status;
use sake_geom::Size;
use sake_kernel32_core::handles::FileKey;
use sake_save::Save;
use sake_winapi::error::WinError;
use sake_winapi::guest::Va;
use sake_winapi::step::{Answer, Halt, Operation, Step};

use crate::image::calls::State;
use crate::image::create::owned_size;
use crate::image::sheets::Source;
use crate::image::stream::{format_of, lay, read_picture, unmeasured};
use crate::objects::{Shelf, answer, give, give_nothing, refused};
use crate::reading::{Failure, Got, Wanted};

/// 頼みを待つ読み込み。
#[derive(Clone, Debug, PartialEq, Eq, Save)]
pub enum Loading {
    /// 中身を待つ。
    Opening {
        /// 失敗の状態。
        failure: Status,
        /// 出力先。
        out: Va,
    },
    /// 読めないファイルを閉じるのを待つ。
    Refusing {
        /// 失敗の状態。
        failure: Status,
    },
    /// 開いたままにするのを待つ。
    Keeping {
        /// 出力先。
        out: Va,
        /// ファイル。
        file: FileKey,
        /// 中身。
        data: Vec<u8>,
    },
    /// 画素のブロックを待つ。
    Allocating {
        /// 出力先。
        out: Va,
        /// ファイル。
        file: FileKey,
        /// 中身。
        data: Vec<u8>,
    },
    /// 画素を確保できなかったファイルを閉じるのを待つ。
    Abandoning,
}

/// 最後のエラーを `error` にする状態 `status` の答え。
const fn told(status: Status, error: WinError) -> Answer {
    let mut told = answer(status);
    told.error = Some(error);
    told
}

/// 開けなかったファイルの最後のエラー。
fn error_of(failure: Failure) -> Result<WinError, Halt> {
    Ok(match failure {
        Failure::Name(error) => error,
        Failure::Missing => WinError::FILE_NOT_FOUND,
        Failure::Empty => WinError::FILE_INVALID,
        Failure::NoDirectory => WinError::PATH_NOT_FOUND,
        Failure::Shared => WinError::SHARING_VIOLATION,
        Failure::Unopenable => WinError::ACCESS_DENIED,
        Failure::TooLarge | Failure::NoResources => return Err(unmeasured()),
    })
}

/// `block` に画素を写した絵を作り、ポインタを `out` へ渡す。ファイルは絵が持つ。
fn keep(mut state: State<'_>, (out, file): (Va, FileKey), loaded: &Loaded, block: u32) -> Result<Answer, Halt> {
    let Some(key) = lay(&mut state, loaded, block)? else { return Err(unmeasured()) };
    if let Some(sheet) = state.sheets.held.get_mut(&key) {
        sheet.flags = loaded.flags;
        sheet.source = Some(Source { stream: 0, holds: 0, file: Some(file) });
    }
    let mut given = give(Shelf { made: state.made, table: state.images }, &mut state.guest, Image::of(key), out)?;
    given.error = Some(WinError::SUCCESS);
    Ok(given)
}

/// 読み始める。
fn start(state: &State<'_>, failure: Status, (name, out): (Va, Va)) -> Step<Wanted, Loading> {
    match refused(state.running, &[name, out]) {
        Some(status) => Step::Done(answer(status)),
        None => Step::Ask(Wanted::Open { name, writers: false, clear: out }, Loading::Opening { failure, out }),
    }
}

/// 頼みの済んだ後を進める。
fn resume(mut state: State<'_>, next: Loading, reply: Got) -> Result<Step<Wanted, Loading>, Halt> {
    match (next, reply) {
        (Loading::Opening { failure, out }, Got::Failed(why)) => {
            let error = error_of(why)?;
            let mut given = give_nothing(&mut state.guest, failure, out)?;
            given.error = Some(error);
            Ok(Step::Done(given))
        }
        (Loading::Opening { failure, out }, Got::Read { file, data }) => match read_picture(&data)? {
            None => Ok(Step::Ask(Wanted::Finish { file, read: 0 }, Loading::Refusing { failure })),
            Some(_) => Ok(Step::Ask(Wanted::Keep(file), Loading::Keeping { out, file, data })),
        },
        (Loading::Refusing { failure }, Got::Done) => Ok(Step::Done(told(failure, WinError::SUCCESS))),
        (Loading::Keeping { out, file, data }, Got::Done) => {
            let loaded = read_picture(&data)?.ok_or_else(unmeasured)?;
            let size = Size { width: loaded.size.0, height: loaded.size.1 };
            match owned_size(format_of(loaded.shape), size) {
                Some((_, bytes)) => Ok(Step::Ask(Wanted::Block(bytes), Loading::Allocating { out, file, data })),
                None => Ok(Step::Ask(Wanted::Finish { file, read: 0 }, Loading::Abandoning)),
            }
        }
        (Loading::Allocating { out, file, data }, Got::Block(block)) => {
            let Some(block) = block else { return Ok(Step::Ask(Wanted::Finish { file, read: 0 }, Loading::Abandoning)) };
            let loaded = read_picture(&data)?.ok_or_else(unmeasured)?;
            Ok(Step::Done(keep(state, (out, file), &loaded, block)?))
        }
        (Loading::Abandoning, Got::Done) => Ok(Step::Done(told(Status::OutOfMemory, WinError::NOT_ENOUGH_MEMORY))),
        (Loading::Opening { .. } | Loading::Refusing { .. } | Loading::Keeping { .. } | Loading::Allocating { .. } | Loading::Abandoning, Got::Failed(_) | Got::Read { .. } | Got::Done | Got::Block(_)) => {
            Err(Halt::Broken(Broken::State("ファイルの読み込みの頼みと違う答え")))
        }
    }
}

/// `GdipLoadImageFromFile(名前, 出力先)` と `GdipLoadImageFromFileICM`。
///
/// # 契約
/// - 拒む: 読み手と共有できないのではない理由で読めない大きなファイルか、読み込みを出せなければ `UnmeasuredImage`、番号が尽きれば `ObjectsRunOut`、書けなければ access violation
/// - 後: 起きていなければ GdiplusNotInitialized、NULL があれば InvalidParameter。開けないファイルは CreateFileW のエラー、空のファイルは ERROR_FILE_INVALID を最後のエラーにして、出力先に NULL を書いて OutOfMemory。読めないファイルは閉じて OutOfMemory で最後のエラーは 0。画素を確保できなければ OutOfMemory。他は絵を渡して Ok @test(sake::guests gdipfile::the_default_host_matches_windows)
pub struct LoadImageFile;

/// `GdipCreateBitmapFromFile(名前, 出力先)` と `GdipCreateBitmapFromFileICM`。
///
/// # 契約
/// - 拒む: [`LoadImageFile`] の拒むもの
/// - 後: [`LoadImageFile`] と同じで、開けないファイルと読めないファイルの状態だけが InvalidParameter @test(sake::guests gdipfile::the_default_host_matches_windows)
pub struct CreateBitmapFile;

/// 失敗の状態が `$failure` の読み込みの行を作る。
macro_rules! loading {
    ($name:ident, $failure:expr) => {
        impl Operation for $name {
            type Args = (Va, Va);
            type State<'a> = State<'a>;
            type Ask = Wanted;
            type Next = Loading;

            fn start(state: State<'_>, args: Self::Args) -> Result<Step<Wanted, Loading>, Halt> {
                Ok(start(&state, $failure, args))
            }

            fn resume(state: State<'_>, next: Loading, reply: Got) -> Result<Step<Wanted, Loading>, Halt> {
                resume(state, next, reply)
            }
        }
    };
}

loading!(LoadImageFile, Status::OutOfMemory);
loading!(CreateBitmapFile, Status::InvalidParameter);

#[cfg(test)]
mod tests;
