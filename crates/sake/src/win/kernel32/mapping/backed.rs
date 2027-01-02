//! ファイルを裏にする読むだけ (PAGE_READONLY) と書くまで共有 (PAGE_WRITECOPY) の写像。
//!
//! 写像を作るときに、ファイルの中身を写像の大きさまで実体へ読み込む (末尾のページの残りは 0)。読み終えるまで
//! 呼び出したスレッドを待たせる ([`crate::win::Whole::Section`])。見え方からファイルへ書くことは無いので、
//! ファイルと食い違うのは WriteFile だけで、書く要求を出すときに同じ内容を実体へも書く ([`written`])。
//! 読み込みの途中の書き込みは覚えておいて、読み終えた中身の上に書く。

use core::fmt::Debug;

use kome::{IoId, ThreadId};
use sake_kernel32_core::mapping::create::Contents;
use sake_save::Save;
use sake_winfiles::whole::Unread;

use super::align_up;
use crate::end::End;
use crate::guest::PAGE;
use sake_kernel32_core::memory::spot::Spot;
use crate::host::{FoldedPath, Payload, Transfer};
use crate::svc::files::FileKey;
use crate::win::cases::Kernel32Case;
use crate::win::ctx::Ctx;
use crate::win::kernel32::Kernel32;
use crate::win::handles::Object;
use crate::win::kernel32::file::{issue, whole_bytes};
use crate::win::leaf::Finished;
use crate::win::step::{Arrived, Carried, Carry, Keep, whole};
use crate::win::{Answered, Env, Outgoing, Pending, Reply, Whole, Windows, state};
use sake_ordered::BTreeMap;

/// 読み込みの途中の写像 (中身を待つスレッドから)。
pub(in crate::win) type SectionReads = BTreeMap<ThreadId, SectionRead>;

/// 中身を読んでいる写像。
#[derive(Debug, Save)]
pub struct SectionRead {
    /// 読む要求。
    pub io: IoId,
    /// 裏のファイルの道筋 (読む間に消えるか置き換わったら None)。
    pub path: Option<FoldedPath>,
    /// 写像の大きさ。
    pub len: u32,
    /// 読むバイト数。
    pub asked: u32,
    /// 読み始めてから同じファイルへ書いた、位置と内容。
    pub writes: Vec<(u64, Payload)>,
}

impl Carry<Kernel32> for Contents {
    fn carry<N: Save + Clone + Debug + 'static>(self, ctx: &mut Ctx<'_, '_, Kernel32>, keep: Keep<N>) -> Result<Carried<Result<Vec<u8>, Kernel32Case>, N>, End> {
        let Contents { file, asked, len } = self;
        let Some(Object::File(key)) = ctx.core().handles.get(file) else { return Err(state("写像のファイルのハンドルが無い")) };
        let open = ctx.core().files.get(key).ok_or(state("ハンドルの指すファイルが無い"))?;
        let (token, path) = (open.token(), open.path().clone());
        let Some(io) = issue(ctx, Outgoing::Storage(Transfer::Read { file: token, offset: 0, len: asked }), Some(key))? else {
            return Ok(Carried::Now(Err(Kernel32Case::FileMappingOutOfResources), keep));
        };
        let thread = ctx.thread();
        ctx.dll_mut().section_reads.insert(thread, SectionRead { io, path: Some(path), len, asked, writes: Vec::new() });
        whole::parked(ctx, keep.resume())?;
        Ok(Carried::Later(Reply::Block(Pending::Whole { io, file: key, reader: Whole::Section, answer: None })))
    }

    fn received(arrived: Arrived<'_>) -> Result<Result<Vec<u8>, Kernel32Case>, End> {
        Ok(arrived.whole()?.map(<[u8]>::to_vec).map_err(|_| Kernel32Case::FileMappingReadFailed))
    }
}

/// スレッド `thread` の待つ写像の中身の読み込みが終端した。中身を覚える。ファイルはゲストのものなので閉じない。写像は、待ちが解けてから続きが作る。
pub(in crate::win) fn settled(win: &mut Windows, env: &mut Env<'_>, thread: ThreadId, Finished { file, outcome, data, .. }: Finished<'_>) -> Result<Answered, End> {
    let asked = win.own.kernel32.section_reads.get(&thread).ok_or(state("写像の無いファイルの読み込み"))?.asked;
    win.core.files.end(file, 0, None, env.host);
    let read = whole_bytes(outcome, u64::from(asked), data)?.map(<[u8]>::to_vec).ok_or(Unread::Changed);
    whole::arrived(win, thread, read)
}

/// 開いているファイル `file` の位置 `offset` へ `data` を書く要求を出す: そのファイルを裏にする写像にも同じ内容を書き、
/// 読み込みの途中の写像には覚えさせる。
///
/// # 契約
/// - 拒む: 表に無いファイルか、写像の実体へ書けなければ `state` の失敗
/// - 後: `file` の道筋を裏にするどの写像も、実体に収まる部分に `data` を持つ。読み込みの途中の写像は書いた順に覚える (guest/filemapro.golden の same.*) @test(sake::guests filemapro::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, FileKey, u64, &Payload) -> Result<(), End>)]
pub fn written(ctx: &mut Ctx<'_, '_, Kernel32>, file: FileKey, offset: u64, data: &Payload) -> Result<(), End> {
    let (dll, core, env) = ctx.parts();
    let path = core.files.get(file).ok_or(state("書くファイルが無い"))?.path();
    for read in dll.section_reads.values_mut() {
        if read.path.as_ref() == Some(path) {
            read.writes.push((offset, data.clone()));
        }
    }
    for section in dll.mappings.sections.values() {
        if section.file.as_ref() == Some(path) && section.image.is_some() {
            return Err(crate::end::End::Unsupported(crate::end::Unsupported::Api { api: "WriteFile", case: crate::win::cases::Kernel32Case::UnmeasuredImageMapping.into() }));
        }
        if section.file.as_ref() != Some(path) {
            continue;
        }
        let whole = align_up(section.len, sake_mem::guest::To(PAGE)).ok_or(state("写像の大きさ"))?;
        if let Some(bytes) = (Spot { whole: u64::from(whole), offset }).inside(data.bytes())
            && !env.write_shared(section.backing, offset, bytes)
        {
            return Err(state("写像の実体へ書けない"));
        }
    }
    Ok(())
}

