//! winmm の RIFF のファイル (mmio の関数)。
//!
//! 処理は `sake_winmm_core::mmio` にあり、ここは状態を貸して、呼び手の手続き・kernel32 の関数・プロセスのヒープ・最後のエラーの
//! 頼みを運ぶ。規則は Windows 実機 guest/mmiomem.golden・guest/mmiofirst.golden・guest/mmiowrite.golden・guest/mmiofile.golden・
//! guest/mmioproc.golden・guest/mmiostep.golden・guest/mmiofail.golden・guest/mmioname.golden・guest/mmiowide.golden。

use sake_num::{Absent, OrAbsent as _};
use sake_save::Save;

use sake::end::End;
use sake::win::api::{Api, api};
use sake::win::ctx::Ctx;
use sake::win::geom::Span;
use sake::win::step::{Arrived, Carried, Carry, Keep};
use sake::win::state;
use sake_winapi::invoke::{Invoke, Returned};
use sake_winapi::word::Word;
use sake_winmm_core::mmio::calls::{BuiltIn, InstallProcedure, get_info, set_info};
use sake_winmm_core::mmio::entry::{Open, StringToFourcc};
use sake_winmm_core::mmio::procs::{DISK, MEMORY};
use sake_winmm_core::mmio::rows::{Advance, Ascend, Close, CreateChunk, Descend, Flush, Read, Running, Seek, SendMessage, SetBuffer, Write};
use sake_winmm_core::mmio::run::{Block, Handling, Kernel, Reach, Reached};
use sake_winmm_core::mmio::table::Mmio;

use super::Winmm;
use super::needs::{self, Entry};

/// 実装している mmio の関数。
pub static APIS: [Api; 19] = [
    api!(Winmm, "mmioOpenA", step(handling) Open<false>, loads Unmeasured),
    api!(Winmm, "mmioOpenW", step(handling) Open<true>, loads Unmeasured),
    api!(Winmm, "mmioClose", step(handling) Running<Close>),
    api!(Winmm, "mmioRead", step(handling) Running<Read>),
    api!(Winmm, "mmioWrite", step(handling) Running<Write>),
    api!(Winmm, "mmioSeek", step(handling) Running<Seek>),
    api!(Winmm, "mmioGetInfo", pure(handling) get_info),
    api!(Winmm, "mmioSetInfo", pure(handling) set_info),
    api!(Winmm, "mmioSetBuffer", step(handling) Running<SetBuffer>),
    api!(Winmm, "mmioFlush", step(handling) Running<Flush>),
    api!(Winmm, "mmioAdvance", step(handling) Running<Advance>),
    api!(Winmm, "mmioInstallIOProcA", step(installing) InstallProcedure),
    api!(Winmm, "mmioInstallIOProcW", step(installing) InstallProcedure),
    api!(Winmm, "mmioSendMessage", step(handling) Running<SendMessage>),
    api!(Winmm, "mmioDescend", step(handling) Running<Descend>),
    api!(Winmm, "mmioAscend", step(handling) Running<Ascend>),
    api!(Winmm, "mmioCreateChunk", step(handling) Running<CreateChunk>),
    api!(Winmm, "mmioStringToFOURCCA", step(handling) StringToFourcc<false>),
    api!(Winmm, "mmioStringToFOURCCW", step(handling) StringToFourcc<true>),
];

/// mmio の関数の借りる状態。
fn handling<'a>(ctx: &'a mut Ctx<'_, '_, Winmm>) -> Handling<'a> {
    let process = ctx.process();
    let word = if ctx.view().is_wide() { Word::Wide } else { Word::Narrow };
    let (winmm, core, env) = ctx.parts();
    Handling { guest: sake::win::step::Guest::new(env, process), mmio: &mut winmm.mmio, code_page: core.code_page, word }
}

/// 手続きの表を借りる。
fn installing<'a>(ctx: &'a mut Ctx<'_, '_, Winmm>) -> &'a mut Mmio {
    &mut ctx.dll_mut().mmio
}

/// winmm の中の手続きの番地 ('MEM ' か、他は 'DOS ')。
///
/// # 契約
/// - 拒む: 境界の入口が尽きたら `Unsupported`
/// - 後: 符号ごとに一つの、NULL でない番地 @test(sake::guests mmioproc::the_default_host_matches_windows) @test(sake::guests mmiowide::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 新しい入口を足した後で範囲を超えると分かる
#[flux_rs::spec(fn(&mut Ctx<Winmm>, u32) -> Result<u32, End>)]
fn built_in(ctx: &mut Ctx<'_, '_, Winmm>, code: u32) -> Result<u32, End> {
    needs::entry(ctx, Entry::Procedure(if code == MEMORY { "mmioMemIOProc" } else { "mmioDOSIOProc" }))
}

impl Carry<Winmm> for BuiltIn {
    fn carry<N: Save + Clone + core::fmt::Debug + 'static>(self, ctx: &mut Ctx<'_, '_, Winmm>, keep: Keep<N>) -> Result<Carried<u32, N>, End> {
        Ok(Carried::Now(built_in(ctx, if self.memory { MEMORY } else { DISK })?, keep))
    }

    fn received(_: Arrived<'_>) -> Result<u32, End> {
        Err(state("手続きの番地はその場で分かる"))
    }
}

/// ゲストの関数の呼び出し `invoke` を始める。
fn invoked<N: Save + Clone + core::fmt::Debug + 'static>(invoke: Invoke, ctx: &mut Ctx<'_, '_, Winmm>, keep: Keep<N>) -> Result<Carried<Reached, N>, End> {
    Ok(match <Invoke as Carry<Winmm>>::carry(invoke, ctx, keep)? {
        Carried::Now(returned, keep) => Carried::Now(Reached::Returned(returned), keep),
        Carried::Later(reply) => Carried::Later(reply),
    })
}

impl Carry<Winmm> for Reach {
    fn carry<N: Save + Clone + core::fmt::Debug + 'static>(self, ctx: &mut Ctx<'_, '_, Winmm>, keep: Keep<N>) -> Result<Carried<Reached, N>, End> {
        let now = match self {
            Reach::Procedure(invoke) => return invoked(invoke, ctx, keep),
            Reach::Kernel { function, args } => {
                let target = needs::entry(ctx, Entry::Kernel(Kernel::name(function)))?;
                return invoked(Invoke { target, args }, ctx, keep);
            }
            Reach::Gate { memory } => Reached::Gate(built_in(ctx, if memory { MEMORY } else { DISK })?),
            Reach::Heap(Block::Take(size)) => Reached::Block(ctx.heap_alloc(size)?.absent(Absent::NotFound, 0)),
            Reach::Heap(Block::Resize { at, size }) => Reached::Block(ctx.heap_resize(Span { start: at, len: size })?.absent(Absent::NotFound, 0)),
            Reach::Heap(Block::Free(at)) => Reached::Freed(ctx.heap_free(at)),
            Reach::Error(error) => {
                ctx.set_last_error(error)?;
                Reached::Set
            }
            Reach::Search(name) => {
                let found = needs::find_file(ctx, "mmioOpenA", &name)?;
                if let Err(error) = found {
                    ctx.set_last_error(error)?;
                }
                Reached::Found(found)
            }
        };
        Ok(Carried::Now(now, keep))
    }

    fn received(arrived: Arrived<'_>) -> Result<Reached, End> {
        match arrived {
            Arrived::Long(..) => Err(state("x64 の手続きの 32 ビットに収まらない答え")),
            Arrived::Returned(value, blocks) => Ok(Reached::Returned(Returned { value, blocks: blocks.to_vec() })),
            Arrived::Woken(_) => Err(state("関数の戻りを待つ続きに、待ちの解けた知らせが届いた")),
        }
    }
}
