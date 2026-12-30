//! `GdipPrivateAddFontFile`。測った出力は guest/gdipfam.golden。

use sake_core::end::Broken;
use sake_gdiplus_rules::status::Status;
use sake_save::Save;
use sake_winapi::args::GpCollection;
use sake_winapi::error::WinError;
use sake_winapi::guest::Va;
use sake_winapi::step::{Answer, Halt, Operation, Step};

use crate::cases::GdiplusCase;
use crate::font::calls::State;
use crate::objects::{answer, held};
use crate::reading::{Failure, Got, Wanted};

/// 頼みを待つ追加。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub enum Adding {
    /// 中身を待つ。
    Opening(u32),
    /// ファイルを閉じるのを待つ。
    Closing,
}

/// 状態 `status` の答えで、最後のエラーを `error` にする。
const fn told(status: Status, error: WinError) -> Answer {
    let mut told = answer(status);
    told.error = Some(error);
    told
}

/// 開けなかったファイルの答え。
fn unopened(why: Failure) -> Result<Answer, Halt> {
    Ok(match why {
        Failure::Missing | Failure::NoDirectory => told(Status::FileNotFound, WinError::FILE_NOT_FOUND),
        Failure::Empty => told(Status::Ok, WinError::FILE_INVALID),
        Failure::Unopenable => told(Status::GenericError, WinError::ACCESS_DENIED),
        Failure::Name(_) | Failure::Shared | Failure::TooLarge | Failure::NoResources => return Err(Halt::Refused(GdiplusCase::UnopenableFontFile.into())),
    })
}

/// `GdipPrivateAddFontFile(集まり, 名前)`。
///
/// # 契約
/// - 拒む: 知らないポインタは `UnknownObject`、ゲストへ誤りを返す名前か、共有できないか 4 GiB を超えるか読み込みを出せないファイルは `UnopenableFontFile`、[`Tables::add_faces`](crate::font::tables::Tables::add_faces) の拒むもの
/// - 後: 集まりか名前が NULL なら InvalidParameter。空の名前は ERROR_INVALID_PARAMETER で FileNotFound、無いファイルは ERROR_FILE_NOT_FOUND で FileNotFound、ディレクトリは ERROR_ACCESS_DENIED で GenericError、空のファイルは ERROR_FILE_INVALID で Ok。他は読み終えた中身の族を加え (書体でなければ何も加えない)、ファイルを閉じて Ok で、最後のエラーは 0 @test(sake::guests gdipfam::the_default_host_matches_windows)
pub struct AddFontFile;

impl Operation for AddFontFile {
    type Args = (GpCollection, Va);
    type State<'a> = State<'a>;
    type Ask = Wanted;
    type Next = Adding;

    fn start(mut state: State<'_>, (collection, name): Self::Args) -> Result<Step<Wanted, Adding>, Halt> {
        if let Err(status) = held(state.tables.collections, collection.0)? {
            return Ok(Step::Done(answer(status)));
        }
        if name.get() == 0 {
            return Ok(Step::Done(answer(Status::InvalidParameter)));
        }
        if state.guest.read_vec(name, 2)? == [0, 0] {
            return Ok(Step::Done(told(Status::FileNotFound, WinError::INVALID_PARAMETER)));
        }
        Ok(Step::Ask(Wanted::Open { name, writers: true, clear: Va::new(0) }, Adding::Opening(collection.0)))
    }

    fn resume(mut state: State<'_>, next: Adding, reply: Got) -> Result<Step<Wanted, Adding>, Halt> {
        match (next, reply) {
            (Adding::Opening(_), Got::Failed(why)) => Ok(Step::Done(unopened(why)?)),
            (Adding::Opening(collection), Got::Read { file, data }) => {
                state.tables.add_faces(collection, &data, true)?;
                let read = u64::try_from(data.len()).map_err(|_| Halt::Refused(GdiplusCase::UnopenableFontFile.into()))?;
                Ok(Step::Ask(Wanted::Finish { file, read }, Adding::Closing))
            }
            (Adding::Closing, Got::Done) => Ok(Step::Done(told(Status::Ok, WinError::SUCCESS))),
            (Adding::Opening(_) | Adding::Closing, Got::Failed(_) | Got::Read { .. } | Got::Done | Got::Block(_)) => Err(Halt::Broken(Broken::State("書体のファイルの読み込みの頼みと違う答え"))),
        }
    }
}

#[cfg(test)]
mod tests;
