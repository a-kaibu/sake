//! 表の行の型。

use sake_winapi::encoding::Letters;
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

    /// 呼ばれたとき。
    ///
    /// # Errors
    ///
    /// 答えずに止まる訳。
    fn begin(state: Making<'_>, args: Self::Args) -> Result<Step<Wanted, Next>, Halt>;
}

/// `CreateMetaFileA`・`CreateMetaFileW`。
#[derive(Debug)]
pub struct Creating<L>(PhantomData<L>);

/// `CreateEnhMetaFileA`・`CreateEnhMetaFileW`。
#[derive(Debug)]
pub struct CreatingEnhanced<L>(PhantomData<L>);

/// `CloseMetaFile`・`CloseEnhMetaFile`。
#[derive(Debug)]
pub struct Closing<F>(PhantomData<F>);

/// `DeleteMetaFile`・`DeleteEnhMetaFile`。
#[derive(Debug)]
pub struct Deleting<F>(PhantomData<F>);

/// 閉じる行と消す行の、メタファイルの形の印。
pub trait Form: 'static {
    /// 形。
    const FORMAT: Format;
}

/// Windows のメタファイル (WMF)。
#[derive(Debug)]
pub struct Windows;

/// 拡張メタファイル (EMF)。
#[derive(Debug)]
pub struct Enhanced;

impl Form for Windows {
    const FORMAT: Format = Format::Windows;
}

impl Form for Enhanced {
    const FORMAT: Format = Format::Enhanced;
}

impl<L: Letters> Row for Creating<L> {
    type Args = (Va,);

    fn begin(mut state: Making<'_>, (name,): Self::Args) -> Result<Step<Wanted, Next>, Halt> {
        creating::windows(&mut state, (name, L::ENCODING))
    }
}

impl<L: Letters> Row for CreatingEnhanced<L> {
    type Args = (Hdc, Va, Va, Va);

    fn begin(mut state: Making<'_>, args: Self::Args) -> Result<Step<Wanted, Next>, Halt> {
        creating::enhanced(&mut state, args, L::ENCODING)
    }
}

impl<F: Form> Row for Closing<F> {
    type Args = (RecordableDc,);

    fn begin(mut state: Making<'_>, (dc,): Self::Args) -> Result<Step<Wanted, Next>, Halt> {
        close(&mut state, Hgdi(dc.0), F::FORMAT)
    }
}

impl<F: Form> Row for Deleting<F> {
    type Args = (Hgdi,);

    fn begin(mut state: Making<'_>, (handle,): Self::Args) -> Result<Step<Wanted, Next>, Halt> {
        Ok(delete(&mut state, handle, F::FORMAT))
    }
}

/// 行 `R` の関数。
#[derive(Debug)]
pub struct FileRow<R>(PhantomData<R>);

impl<R: Row> Operation for FileRow<R> {
    type Args = R::Args;
    type State<'a> = Making<'a>;
    type Ask = Wanted;
    type Next = Next;

    fn start(state: Making<'_>, args: R::Args) -> Result<Step<Wanted, Next>, Halt> {
        R::begin(state, args)
    }

    fn resume(state: Making<'_>, next: Next, got: Got) -> Result<Step<Wanted, Next>, Halt> {
        settled(state, next, got)
    }
}

/// `CreateMetaFileA`・`CreateMetaFileW`。
pub type CreateMetaFile<L> = FileRow<Creating<L>>;
/// `CreateEnhMetaFileA`・`CreateEnhMetaFileW`。
pub type CreateEnhMetaFile<L> = FileRow<CreatingEnhanced<L>>;
/// `CloseMetaFile`・`CloseEnhMetaFile`。
pub type Close<F> = FileRow<Closing<F>>;
/// `DeleteMetaFile`・`DeleteEnhMetaFile`。
pub type Delete<F> = FileRow<Deleting<F>>;
