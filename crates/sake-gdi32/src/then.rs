//! 手続きが戻った後と、ファイルを読み終えた後の、gdi32 の続き。
//!
//! 土台は、どの DLL の続きかだけを知っていて、中身は gdi32 だけが読む ([`sake::win::leaf`])。

use sake_save::Save;

use super::Gdi;
use sake::end::End;
use sake::win::gui::Beneath;
use sake::win::{Reply, state};
use sake::win::api::Dll;
use sake::win::callback::Then;
use sake::win::ctx::Ctx;
use sake::win::leaf::{Continues, Continuing, Hooks, Leaf, Proceed, Reads, enter, then};

/// 続きとファイルの読み込みを gdi32 に渡す定め。
pub static LEAF: Leaf = Leaf {
    dll: Dll::Gdi32,
    tables: super::TABLES,
    entries: &[],
    reads: Some(Reads {
        settled: |loans, process, at, finished| {
            let mut ctx = enter::<Gdi>(loans, process, at)?;
            if ctx.dll().meta_writes.contains_key(&finished.io) {
                super::metafile::settled(&mut ctx, finished)
            } else {
                super::text::fontfile::settled(&mut ctx, finished)
            }
        },
        resumed: Some(|loans, process, at, io| {
            let (reading, writing) = {
                let mut ctx: Ctx<'_, '_, Gdi> = enter(loans, (&mut *process.0, &mut *process.1), at)?;
                (ctx.dll_mut().font_reads.remove(&io), ctx.dll_mut().meta_writes.remove(&io))
            };
            if let Some(reading) = reading {
                let (resume, blocks) = reading.arrived()?;
                return sake::win::step::arrived(resume, loans, process, at, &blocks).map(Some);
            }
            let Some(writing) = writing else { return Ok(None) };
            let (resume, blocks) = writing.arrived()?;
            sake::win::step::arrived(resume, loans, process, at, &blocks).map(Some)
        }),
        forget: |loans, win, io| {
            let gdi = <Gdi as Beneath>::lend(loans.gui(), win.process()).ok_or(state("gdi32 の状態"))?;
            gdi.font_reads.remove(&io);
            gdi.meta_writes.remove(&io);
            Ok(())
        },
    }),
    interfaces: &[],
    classes: &[],
    hooks: Hooks::NONE,
    continues: Some(Proceed::of::<Gdi>()),
};

impl Continuing for Gdi {
    const DLL: Dll = Dll::Gdi32;

    type Next = GdiThen;
}

/// 手続きが戻った後の続き。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub enum GdiThen {
    /// EnumFontFamiliesExA の次の書体 ([`super::text::fontlist`])。
    Fonts,
}

impl GdiThen {
    /// 呼び出しの記録に入れる形。
    #[must_use]
    pub fn then(self) -> Then {
        then::<Gdi>(&self)
    }
}

impl Continues for Gdi {
    #[flux_rs::spec(fn(&mut Ctx<Gdi>, GdiThen, u32, &[Vec<u8>]) -> Result<Reply, End>)]
    fn returned(ctx: &mut Ctx<'_, '_, Gdi>, next: GdiThen, result: u32, _: &[Vec<u8>]) -> Result<Reply, End> {
        let (thread, page) = (ctx.thread(), ctx.core().code_page);
        match next {
            GdiThen::Fonts => super::text::fontlist::returned(ctx.dll_mut(), page, thread, result),
        }
    }
}
