//! ファイルを読み書きし終えた後の、gdi32 の続き。
//!
//! 土台は、どの DLL の続きかだけを知っていて、中身は gdi32 だけが読む ([`sake::win::leaf`])。

use super::Gdi;
use sake::win::gui::Beneath;
use sake::win::state;
use sake::win::api::Dll;
use sake::win::ctx::Ctx;
use sake::win::leaf::{Hooks, Leaf, Reads, enter};

/// ファイルの読み込みを gdi32 に渡す定め。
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
    continues: None,
};
