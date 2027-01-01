//! ファイルを裏にする読むだけ (PAGE_READONLY) と書くまで共有 (PAGE_WRITECOPY) の写像。
//!
//! 写像を作るときに、ファイルの中身を写像の大きさまで実体へ読み込む (末尾のページの残りは 0)。読み終えるまで
//! 呼び出したスレッドを待たせる ([`crate::win::Whole::Section`])。見え方からファイルへ書くことは無いので、
//! ファイルと食い違うのは WriteFile だけで、書く要求を出すときに同じ内容を実体へも書く ([`written`])。
//! 読み込みの途中の書き込みは覚えておいて、読み終えた中身の上に書く。

use sake_save::Save;
use kome::IoId;

use super::{SectionProtect, align_up};
use crate::end::End;
use crate::guest::PAGE;
use sake_kernel32_core::memory::spot::Spot;
use crate::host::{FoldedPath, Payload};
use crate::svc::files::FileKey;
use crate::win::api::Api;
use crate::win::ctx::Ctx;
use crate::win::kernel32::Kernel32;
use crate::win::kernel32::objects::ObjectName;
use crate::win::state;
use sake_ordered::BTreeMap;

/// 読み込みの途中の写像 (kome の要求から)。
pub(in crate::win) type SectionReads = BTreeMap<IoId, SectionRead>;

/// 読んだ中身の使い道。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub enum Purpose {
    /// 呼んだプログラムの写像 (CreateFileMapping)。
    Mapping,
    /// 像の写像 (SEC_IMAGE)。
    Image,
    /// データとして読み込むモジュール (LOAD_LIBRARY_AS_DATAFILE)。`exclusive` は他の書き込みを断る
    /// (LOAD_LIBRARY_AS_DATAFILE_EXCLUSIVE)。
    Datafile {
        /// 他の書き込みの開き方を断るか。
        exclusive: bool,
    },
}

/// 中身を読んでいる写像。
#[derive(Debug, Save)]
pub struct SectionRead {
    /// 使い道。
    pub purpose: Purpose,
    /// 呼ばれた関数。
    pub api: &'static Api,
    /// 裏のファイルの道筋 (読む間に消えるか置き換わったら None)。
    pub path: Option<FoldedPath>,
    /// 写像の大きさ。
    pub len: u32,
    /// 読むバイト数。
    pub asked: u32,
    /// 区画の保護。
    pub protect: SectionProtect,
    /// 区画の名前。
    pub name: Option<ObjectName>,
    /// 読み始めてから同じファイルへ書いた、位置と内容。
    pub writes: Vec<(u64, Payload)>,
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

