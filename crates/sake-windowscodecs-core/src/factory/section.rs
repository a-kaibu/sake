//! 共有メモリの上のビットマップを作る方法 (WICCreateBitmapFromSection・Ex)。見え方を置くのと物を作るのは殻で、[`Wanted`] で頼む。
//!
//! 全て Windows 実機 (guest/wicsection.golden) で測った。96 dpi で、画素は見え方をそのまま読む。行の幅は確かめない。

use sake_core::end::Broken;
use sake_image::Size;
use sake_save::Save;
use sake_winapi::portable::WordOut;
use sake_winapi::args::{AccessMask, DataLength, Handle, Offset, Span};
use sake_winapi::error::WinError;
use sake_winapi::guest::Va;
use sake_winapi::step::{Answer, Ask, Halt, Operation, Step};

use super::bitmaps::{State, format_at, answered};
use crate::guestly::pointed;
use crate::answering::{Stop, given};
use crate::bitmap::{Bitmap, Held, Pixels};
use crate::grid::Grid;
use crate::lock::Locks;
use crate::mapping::Pixels as Mapped;
use crate::object::Object;
use crate::refusal::{Refusal, of_windows};

#[cfg(test)]
mod tests;

/// 96 dpi の横と縦の解像度 (double の小さい桁の語から)。
const SCREEN: [u32; 4] = [0, 0x4058_0000, 0, 0x4058_0000];
/// 受け取るアクセス (WICSectionAccessLevelRead)。
const SECTION_READ: u32 = 1;

/// 共有メモリのビットマップの殻への頼み。
#[derive(Debug)]
pub enum Wanted {
    /// 共有メモリ `section` の `low` からの `len` バイトを読むだけに置く。
    Map {
        /// 共有メモリのハンドル。
        section: u32,
        /// 始まりの位置。
        low: u32,
        /// 大きさ。
        len: u32,
    },
    /// 参照 1 の物を作る。
    Object(Box<Object>),
}

/// [`Wanted`] の済み方。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Supplied {
    /// 見え方の先頭か、断る Windows のエラー。
    Mapped(Result<u32, WinError>),
    /// 作った物のポインタ。
    Made(u32),
}

impl Ask for Wanted {
    type Reply = Supplied;
}

/// 頼みが済んだ後の続き。
#[derive(Clone, Copy, Debug, Save)]
pub enum Next {
    /// 見え方を置いた。
    Mapped {
        /// 大きさ。
        size: Size,
        /// 画素の形式。
        format: sake_image::Format,
        /// 行の幅。
        stride: u32,
        /// 見え方の中の画素の位置。
        inner: u32,
        /// ポインタの出力先。
        out: WordOut,
    },
    /// 物を作った。
    Made(WordOut),
}

/// 進む先。
type Stepped = Result<Step<Wanted, Next>, Halt>;

/// 引数の組。
struct Asked {
    width: u32,
    height: u32,
    format: Va,
    section: u32,
    stride: u32,
    offset: u32,
    access: u32,
    out: WordOut,
}

/// 確かめて、置く頼みを出す。
fn started(mut state: State<'_>, asked: Asked) -> Stepped {
    let mut fresh = false;
    let planned = given(asked.out.at().get()).map_err(Stop::Refused).and_then(|()| {
        if asked.section == u32::MAX || asked.width == 0 || asked.height == 0 {
            return Err(Refusal::InvalidArgument.into());
        }
        let format = format_at(&mut state, asked.format, &mut fresh)?;
        if asked.access != SECTION_READ {
            return Err(Refusal::InvalidArgument.into());
        }
        let range = Mapped { stride: asked.stride, height: asked.height, offset: asked.offset }.view()?;
        let wanted = Wanted::Map { section: asked.section, low: range.low, len: range.len };
        let size = Size { width: asked.width, height: asked.height };
        Ok((wanted, Next::Mapped { size, format, stride: asked.stride, inner: range.inner, out: asked.out }))
    });
    match planned {
        Ok((wanted, next)) => Ok(Step::Ask(wanted, next)),
        Err(stop) => answered(stop, fresh).map(Step::Done),
    }
}

/// 見え方を置いた後と、物を作った後。
fn resumed(state: State<'_>, next: Next, supplied: Supplied) -> Stepped {
    match (next, supplied) {
        (Next::Mapped { .. }, Supplied::Mapped(Err(error))) => Ok(Step::Done(Answer::fail(error, of_windows(error.number())))),
        (Next::Mapped { size, format, stride, inner, out }, Supplied::Mapped(Ok(view))) => {
            let held = Held { at: Grid { at: view, stride }.shifted(inner).at, stride };
            let bitmap = Bitmap { size, format, resolution: SCREEN, palette: None, locks: Locks::Free, pixels: Pixels::Section { held, view } };
            Ok(Step::Ask(Wanted::Object(Box::new(Object::Bitmap(bitmap))), Next::Made(out)))
        }
        (Next::Made(out), Supplied::Made(address)) => {
            let mut guest = state.guest;
            pointed(&mut guest, out, address)?;
            Ok(Step::Done(Answer::fail(WinError::SUCCESS, 0)))
        }
        _ => Err(Halt::Broken(Broken::State("共有メモリのビットマップの頼みと違う答えが届いた"))),
    }
}

/// WICCreateBitmapFromSection。読むアクセスの Ex と同じ。
pub struct CreateBitmapFromSection;

impl Operation for CreateBitmapFromSection {
    type Args = (Span, Span, Va, Handle, DataLength, Offset, WordOut);
    type State<'a> = State<'a>;
    type Ask = Wanted;
    type Next = Next;

    /// # 契約
    /// - 拒む: [`CreateBitmapFromSectionEx`] と同じ
    /// - 後: 読むアクセスの Ex と同じ @test(sake::guests wicsection::the_default_host_matches_windows) @test(sake_windowscodecs_core::factory::section::tests::the_pixels_are_the_mapped_view)
    fn start(state: State<'_>, (width, height, format, section, stride, offset, out): Self::Args) -> Stepped {
        started(state, Asked { width: width.0, height: height.0, format, section: section.0, stride: stride.0, offset: offset.0, access: SECTION_READ, out })
    }

    fn resume(state: State<'_>, next: Next, supplied: Supplied) -> Stepped {
        resumed(state, next, supplied)
    }
}

/// WICCreateBitmapFromSectionEx。
pub struct CreateBitmapFromSectionEx;

impl Operation for CreateBitmapFromSectionEx {
    type Args = (Span, Span, Va, Handle, DataLength, Offset, AccessMask, WordOut);
    type State<'a> = State<'a>;
    type Ask = Wanted;
    type Next = Next;

    /// # 契約
    /// - 拒む: 形式を読めないか書けなければ access violation。登録されていて測っていない形式は `UnmeasuredFormat` で止まる
    /// - 後: 拒みは出力先の NULL、INVALID_HANDLE_VALUE の共有メモリと 0 の幅か高さ、知らない形式、読むでないアクセス、見え方の範囲、見え方を置けない訳 (最後のエラーもその訳) の順で、出力先は触らない。他は最後のエラーを 0 にし、共有メモリの画素をそのまま読む 96 dpi のビットマップを書いて S_OK @test(sake::guests wicsection::the_default_host_matches_windows) @test(sake_windowscodecs_core::factory::section::tests::the_pixels_are_the_mapped_view)
    fn start(state: State<'_>, (width, height, format, section, stride, offset, access, out): Self::Args) -> Stepped {
        started(state, Asked { width: width.0, height: height.0, format, section: section.0, stride: stride.0, offset: offset.0, access: access.0, out })
    }

    fn resume(state: State<'_>, next: Next, supplied: Supplied) -> Stepped {
        resumed(state, next, supplied)
    }
}
