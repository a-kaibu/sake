//! `DeleteDC`。

use sake_ordered::BTreeSet;
use sake_winapi::alloc::Unmap;
use sake_winapi::args::RecordableDc;
use sake_winapi::error::WinError;
use sake_winapi::guest::Va;
use sake_winapi::step::{Answer, Halt, Operation, Step};

use super::{Table, Unmapped, answered, refused};
use crate::cases::Gdi32Case;
use crate::dc::Hgdi;
use crate::display::{Delete, Display, delete_answer};
use crate::metafile::Format;

#[cfg(test)]
mod tests;

/// `DeleteDC` が見て変える表。
pub trait Devices: Table {
    /// メタファイルの DC の形。メタファイルの DC でなければ `None`。
    fn recording_format(&self, dc: Hgdi) -> Option<Format>;

    /// 拡張メタファイルの DC の記録を捨てる。書くファイルは閉じずに持ったままになる (guest/gdimetafile.golden の abandoned)。
    fn abandon_metafile(&mut self, dc: Hgdi);

    /// CreateDCA・CreateICA で作った表示の装置の DC の段階。ほかは `None`。
    fn display_of(&self, dc: Hgdi) -> Option<Display>;

    /// 表示の装置の DC を消す。
    fn delete_display(&mut self, dc: Hgdi);

    /// メモリ DC を消し、選んでいたビットマップを放す。
    fn retire_dc(&mut self, dc: Hgdi);
}

/// `DeleteDC` の借りる状態。
pub struct Deleting<'a> {
    /// GDI の表。
    pub table: &'a mut dyn Devices,
    /// メタファイルを記録している DC。
    pub recording: &'a mut BTreeSet<u32>,
}

/// `DeleteDC`。
///
/// WMF の DC は消せず ERROR_INVALID_HANDLE で FALSE (guest/gdimeta.golden の deletedc)、EMF の DC は消せる
/// (guest/gdimetafile.golden の memory.deletedc)。CreateDCA の表示の装置の DC は、作ったままなら消して TRUE、ReleaseDC の後なら
/// 残して FALSE。もう消した DC は FALSE。他は選んでいたビットマップを放して消し、TRUE。ウィンドウの DC (ReleaseDC・EndPaint で
/// 返す) と DC でないハンドルは扱わない。
pub struct DeleteDc;

/// 返すメモリを返してから TRUE。
fn done(orphans: Vec<Va>) -> Step<Unmap, Unmapped> {
    answered(1, orphans)
}

impl Operation for DeleteDc {
    type Args = (RecordableDc,);
    type State<'a> = Deleting<'a>;
    type Ask = Unmap;
    type Next = Unmapped;

    fn start(lent: Deleting<'_>, (dc,): Self::Args) -> Result<Step<Unmap, Unmapped>, Halt> {
        let Deleting { table, recording } = lent;
        let handle = Hgdi(dc.0);
        match table.recording_format(handle) {
            Some(Format::Windows) => return Ok(Step::Done(Answer::fail(WinError::INVALID_HANDLE, 0))),
            Some(Format::Enhanced) => {
                table.abandon_metafile(handle);
                recording.remove(&dc.0);
                return Ok(done(table.orphans()));
            }
            None => {}
        }
        match table.display_of(handle).map(delete_answer) {
            Some(Delete::Refuse) => return Ok(Step::Done(Answer::new(0))),
            Some(Delete::Remove) => {
                table.delete_display(handle);
                return Ok(Step::Done(Answer::new(1)));
            }
            None => {}
        }
        if table.is_dead_dc(handle) {
            return Ok(Step::Done(Answer::new(0)));
        }
        match table.holds_bitmap(handle) {
            None => return Err(refused(Gdi32Case::NotDc)),
            Some(false) => return Err(refused(Gdi32Case::WindowDcReleasable)),
            Some(true) => {}
        }
        table.retire_dc(handle);
        Ok(done(table.orphans()))
    }

    fn resume(_: Deleting<'_>, next: Unmapped, (): ()) -> Result<Step<Unmap, Unmapped>, Halt> {
        Ok(Step::Done(Answer::new(next.value)))
    }
}
