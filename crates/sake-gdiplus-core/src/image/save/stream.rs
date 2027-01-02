//! `GdipSaveImageToStream`。測った出力は guest/gdipsts.golden。
//!
//! BMP の見出し (パレットを含む) を流れの位置に書き、流れの初めから見出しの長さの所へ移って画素を書く。終わりの位置はファイルの長さで、
//! 流れが長ければその先は残る。最後のエラーはファイルへの保存と同じ。

use sake_gdiplus_rules::pixel::bmp::{self, Saving};
use sake_gdiplus_rules::status::Status;
use sake_save::Save;
use sake_winapi::args::GpImage;
use sake_winapi::guest::Va;
use sake_winapi::step::{Halt, Operation, Step};

use super::{JPEG, PNG, jpeg, png_of, png_writes, BMP, Source, encoded, file_of, source};
use crate::cases::GdiplusCase;
use crate::image::calls::State;
use crate::objects::answer;

/// 流れに書く頼み。流れの位置に `head` を書き、初めから `head` の長さの所へ移って `rest` を書く。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Put {
    /// 流れ。
    pub stream: u32,
    /// 見出し。
    pub head: Vec<u8>,
    /// 画素。
    pub rest: Vec<u8>,
}

/// [`Put`] の済み方。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Done {
    /// ole32 の流れでも SHCreateMemStream の流れでもない。
    Foreign,
    /// 書いた。`first` は BMP の符号化器のプロセスで初めての使用。
    Written {
        /// 初めての使用。
        first: bool,
    },
}

impl sake_winapi::step::Ask for Put {
    type Reply = Done;
}

/// 書くのを待つ保存。
/// 書き終えるのを待つ保存。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub enum Writing {
    /// 値は BMP でない符号化器か。
    Done(bool),
    /// 引数が違うので何も書かずに InvalidParameter を返す。
    Rejected,
}

/// `GdipSaveImageToStream(絵, 流れ, 符号化器, 引数)`。
///
/// # 契約
/// - 拒む: 知らないポインタは `UnknownObject`。BMP の他の GDI+ の符号化器、引数、画素を書けない色の並びは `UnmeasuredSave`。ole32 か SHCreateMemStream の流れでなければ `ForeignImageStream`。読めなければ access violation
/// - 後: 起きていなければ GdiplusNotInitialized、NULL があれば InvalidParameter。知らない符号化器は FileNotFound で流れに触れない。他はモジュールの通り書いて Ok @test(sake::guests gdipsts::the_default_host_matches_windows)
pub struct SaveImageStream;

impl Operation for SaveImageStream {
    type Args = (GpImage, Va, Va, Va);
    type State<'a> = State<'a>;
    type Ask = Put;
    type Next = Writing;

    fn start(mut state: State<'_>, (image, stream, id, params): Self::Args) -> Result<Step<Put, Writing>, Halt> {
        let Source { format, width, encoder: chosen } = match source(&mut state, image, stream, id)? {
            Ok(found) => found,
            Err(told) => return Ok(Step::Done(told)),
        };
        let unmeasured = || Halt::Refused(GdiplusCase::UnmeasuredSave.into());
        if chosen == JPEG {
            let put = |head| Put { stream: stream.get(), head, rest: Vec::new() };
            return Ok(match jpeg::asked(&mut state, image.0, params)? {
                Some(quality) => Step::Ask(put(jpeg::file_of(&mut state, image.0, quality)?), Writing::Done(true)),
                None => Step::Ask(put(Vec::new()), Writing::Rejected),
            });
        }
        if chosen == PNG {
            if !png_writes(&state, image.0, params)? {
                return Err(unmeasured());
            }
            let head = png_of(&mut state, image.0)?;
            return Ok(Step::Ask(Put { stream: stream.get(), head, rest: Vec::new() }, Writing::Done(true)));
        }
        if chosen != BMP {
            return Ok(Step::Done(answer(Status::FileNotFound)));
        }
        if params.get() != 0 || !matches!(bmp::saving(format, width), Saving::Written { .. }) {
            return Err(unmeasured());
        }
        let mut head = file_of(&mut state, image.0)?;
        // 見出しの長さは、ファイルの 10 バイト目からの画素の始まり。
        let start = head.get(10..14).and_then(|at| at.try_into().ok()).map(u32::from_le_bytes).and_then(|at| usize::try_from(at).ok()).filter(|&at| at <= head.len()).ok_or_else(unmeasured)?;
        let rest = head.split_off(start);
        Ok(Step::Ask(Put { stream: stream.get(), head, rest }, Writing::Done(false)))
    }

    fn resume(_: State<'_>, next: Writing, reply: Done) -> Result<Step<Put, Writing>, Halt> {
        match (next, reply) {
            (_, Done::Foreign) => Err(Halt::Refused(GdiplusCase::ForeignImageStream.into())),
            (Writing::Done(other), Done::Written { first }) => Ok(Step::Done(encoded(Status::Ok, first && !other))),
            (Writing::Rejected, Done::Written { first }) => Ok(Step::Done(encoded(Status::InvalidParameter, first))),
        }
    }
}
