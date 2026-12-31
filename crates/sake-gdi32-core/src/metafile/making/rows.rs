//! 表の行の型。

use std::marker::PhantomData;

use sake_winapi::args::{Hdc, RecordableDc};
use sake_winapi::guest::Va;
use sake_winapi::portable::PortableArgs;
use sake_winapi::step::{Halt, Operation, Step};

use super::{Got, Making, Next, Wanted, close, creating, delete, settled};
use crate::dc::Hgdi;
use crate::metafile::Format;

/// 一つの行の、引数の読み方と始め方。
pub trait Row {
    /// 引数の組。
    type Args: PortableArgs;

    /// 呼ばれたとき。`flag` は作る行では UTF-16 の名前、閉じる行と消す行では拡張メタファイル。
    ///
    /// # Errors
    ///
    /// 答えずに止まる訳。
    fn begin(state: Making<'_>, args: Self::Args, flag: bool) -> Result<Step<Wanted, Next>, Halt>;
}

/// `CreateMetaFileA`・`CreateMetaFileW`。
#[derive(Debug)]
pub struct Creating;

/// `CreateEnhMetaFileA`・`CreateEnhMetaFileW`。
#[derive(Debug)]
pub struct CreatingEnhanced;

/// `CloseMetaFile`・`CloseEnhMetaFile`。
#[derive(Debug)]
pub struct Closing;

/// `DeleteMetaFile`・`DeleteEnhMetaFile`。
#[derive(Debug)]
pub struct Deleting;

const fn format_of(enhanced: bool) -> Format {
    if enhanced { Format::Enhanced } else { Format::Windows }
}

impl Row for Creating {
    type Args = (Va,);

    fn begin(mut state: Making<'_>, (name,): Self::Args, wide: bool) -> Result<Step<Wanted, Next>, Halt> {
        creating::windows(&mut state, (name, wide))
    }
}

impl Row for CreatingEnhanced {
    type Args = (Hdc, Va, Va, Va);

    fn begin(mut state: Making<'_>, (reference, name, frame, text): Self::Args, wide: bool) -> Result<Step<Wanted, Next>, Halt> {
        creating::enhanced(&mut state, [reference.0, name.get(), frame.get(), text.get()], wide)
    }
}

impl Row for Closing {
    type Args = (RecordableDc,);

    fn begin(mut state: Making<'_>, (dc,): Self::Args, enhanced: bool) -> Result<Step<Wanted, Next>, Halt> {
        close(&mut state, Hgdi(dc.0), format_of(enhanced))
    }
}

impl Row for Deleting {
    type Args = (Hgdi,);

    fn begin(mut state: Making<'_>, (handle,): Self::Args, enhanced: bool) -> Result<Step<Wanted, Next>, Halt> {
        Ok(delete(&mut state, handle, format_of(enhanced)))
    }
}

/// 行 `R` の関数。
#[derive(Debug)]
pub struct FileRow<R, const FLAG: bool>(PhantomData<R>);

impl<R: Row, const FLAG: bool> Operation for FileRow<R, FLAG> {
    type Args = R::Args;
    type State<'a> = Making<'a>;
    type Ask = Wanted;
    type Next = Next;

    fn start(state: Making<'_>, args: R::Args) -> Result<Step<Wanted, Next>, Halt> {
        R::begin(state, args, FLAG)
    }

    fn resume(state: Making<'_>, next: Next, got: Got) -> Result<Step<Wanted, Next>, Halt> {
        settled(state, next, got)
    }
}

/// `CreateMetaFileA`・`CreateMetaFileW`。`WIDE` なら名前は UTF-16。
pub type CreateMetaFile<const WIDE: bool> = FileRow<Creating, WIDE>;
/// `CreateEnhMetaFileA`・`CreateEnhMetaFileW`。
pub type CreateEnhMetaFile<const WIDE: bool> = FileRow<CreatingEnhanced, WIDE>;
/// `CloseMetaFile`・`CloseEnhMetaFile`。`ENHANCED` なら拡張メタファイル。
pub type Close<const ENHANCED: bool> = FileRow<Closing, ENHANCED>;
/// `DeleteMetaFile`・`DeleteEnhMetaFile`。
pub type Delete<const ENHANCED: bool> = FileRow<Deleting, ENHANCED>;
