//! ファイルを裏にする読むだけ (PAGE_READONLY) と書くまで共有 (PAGE_WRITECOPY) の写像。
//!
//! 写像を作るときに、ファイルの中身を写像の大きさまで実体へ読み込む (末尾のページの残りは 0)。読み終えるまで
//! 呼び出したスレッドを待たせる ([`crate::win::Whole::Section`])。見え方からファイルへ書くことは無いので、
//! ファイルと食い違うのは WriteFile だけで、書く要求を出すときに同じ内容を実体へも書く ([`written`])。
//! 読み込みの途中の書き込みは覚えておいて、読み終えた中身の上に書く。

use sake_save::Save;
use kome::{IoId, IoOutcome};

use super::{SectionProtect, align_up, existing_name, publish};
use crate::end::End;
use crate::guest::{PAGE, host_len, len64};
use crate::host::{FoldedPath, Payload};
use crate::svc::files::FileKey;
use crate::win::api::{Api, unsupported};
use crate::win::cases::Kernel32Case;
use crate::win::ctx::Ctx;
use crate::win::error::WinError;
use crate::win::kernel32::Kernel32;
use crate::win::kernel32::file::whole_bytes;
use crate::win::kernel32::objects::ObjectName;
use crate::win::{Answered, state};
use sake_ordered::BTreeMap;

/// 読み込みの途中の写像 (kome の要求から)。
pub(in crate::win) type SectionReads = BTreeMap<IoId, SectionRead>;

/// 中身を読んでいる写像。
#[derive(Debug, Save)]
pub struct SectionRead {
    /// 呼ばれた関数。
    #[save(1)]
    pub api: &'static Api,
    /// 裏のファイルの道筋 (読む間に消えるか置き換わったら None)。
    #[save(2)]
    pub path: Option<FoldedPath>,
    /// 写像の大きさ。
    #[save(3)]
    pub len: u32,
    /// 読むバイト数。
    #[save(4)]
    pub asked: u32,
    /// 区画の保護。
    #[save(5)]
    pub protect: SectionProtect,
    /// 区画の名前。
    #[save(6)]
    pub name: Option<ObjectName>,
    /// 読み始めてから同じファイルへ書いた、位置と内容。
    #[save(7)]
    pub writes: Vec<(u64, Payload)>,
}

/// 写像の中身の読み込みが終端した。中身を実体に入れて写像を作り、答えを返す。ファイルはゲストのものなので閉じない。
///
/// # 契約
/// - 拒む: 覚えていない要求、読み込みの失敗か取消、実体を作れない、鍵かハンドルが尽きれば `End`
/// - 後: 中身と、読む間に同じファイルへ書いた内容を実体に入れ、新しい写像のハンドルと最後のエラー 0。読む間に同じ名前のオブジェクトができていればその答え @test(sake::guests filemapro::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 読み込みの記録を外した後で止まる
///
/// 篩型で絞らない: 切れ端はどの長さでも (写すだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, IoId, FileKey, IoOutcome, &[u8]) -> Result<Answered, End>)]
pub(in crate::win) fn settled(ctx: &mut Ctx<'_, '_, Kernel32>, io: IoId, file: FileKey, outcome: IoOutcome, data: &[u8]) -> Result<Answered, End> {
    let read = ctx.dll_mut().section_reads.remove(&io).ok_or(state("写像の無いファイルの読み込み"))?;
    {
        let (_, core, env) = ctx.parts();
        core.files.end(file, 0, None, env.host);
    }
    let Some(bytes) = whole_bytes(outcome, u64::from(read.asked), data)? else {
        return Err(unsupported(read.api.name, Kernel32Case::FileMappingReadFailed));
    };
    if let Some(shared) = read.name.as_ref().and_then(|name| ctx.dll().objects.find(name)) {
        return existing_name(ctx, shared);
    }
    let whole = align_up(read.len, sake_mem::guest::To(PAGE)).ok_or(state("写像の大きさ"))?;
    let process = ctx.process();
    let Ok(backing) = ctx.env().create_shared(process, u64::from(whole))? else {
        return Err(unsupported(read.api.name, Kernel32Case::FileMappingOutOfResources));
    };
    let written = std::iter::once((0, bytes)).chain(read.writes.iter().map(|(offset, data)| (*offset, data.bytes())));
    for (offset, bytes) in written {
        if let Some(bytes) = inside(u64::from(whole), offset, bytes)
            && !ctx.env().write_shared(backing, offset, bytes)
        {
            return Err(state("写像の実体へ書けない"));
        }
    }
    let handle = publish(ctx, backing, read.len, (read.protect, false), read.name, read.path)?;
    Ok(Answered { value: handle.0, error: WinError::SUCCESS })
}

/// 大きさ `whole` の実体の位置 `offset` へ書く `data` の、実体に収まる先頭の部分。
///
/// # 契約
/// - 拒む: 位置が実体の外なら `None`
/// - 後: 実体の終わりまでの `data` の先頭 @test(only_the_bytes_inside_the_section_are_written)
///
/// 篩型で絞らない: 位置と切れ端はどの値でも (切り出すだけ)
fn inside(whole: u64, offset: u64, data: &[u8]) -> Option<&[u8]> {
    let room = whole.checked_sub(offset).filter(|room| *room != 0)?;
    let fits = u32::try_from(len64(data.len()).min(room)).map(host_len).ok()?;
    data.get(..fits)
}

/// 開いているファイル `file` の位置 `offset` へ `data` を書く要求を出す: そのファイルを裏にする写像にも同じ内容を書き、
/// 読み込みの途中の写像には覚えさせる。
///
/// # 契約
/// - 拒む: 表に無いファイルか、写像の実体へ書けなければ `state` の失敗
/// - 後: `file` の道筋を裏にするどの写像も、実体に収まる部分に `data` を持つ。読み込みの途中の写像は書いた順に覚える (guest/filemapro.golden の same.*) @test(sake::guests filemapro::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 写像へ書く途中で止まる
///
/// 篩型で絞らない: 位置はどの値でも (実体の外は書かない)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, FileKey, u64, &Payload) -> Result<(), End>)]
pub(in crate::win) fn written(ctx: &mut Ctx<'_, '_, Kernel32>, file: FileKey, offset: u64, data: &Payload) -> Result<(), End> {
    let (dll, core, env) = ctx.parts();
    let path = core.files.get(file).ok_or(state("書くファイルが無い"))?.path();
    for read in dll.section_reads.values_mut() {
        if read.path.as_ref() == Some(path) {
            read.writes.push((offset, data.clone()));
        }
    }
    for section in dll.mappings.sections.values() {
        if section.file.as_ref() != Some(path) {
            continue;
        }
        let whole = align_up(section.len, sake_mem::guest::To(PAGE)).ok_or(state("写像の大きさ"))?;
        if let Some(bytes) = inside(u64::from(whole), offset, data.bytes())
            && !env.write_shared(section.backing, offset, bytes)
        {
            return Err(state("写像の実体へ書けない"));
        }
    }
    Ok(())
}

/// 道筋 `path` のファイルを裏にする写像 (読み込みの途中のものも) のうち最も大きいものの大きさ。
///
/// # 契約
/// - 拒む: そのファイルを裏にする写像が無ければ `None`
/// - 後: 最も大きい写像の大きさ @test(sake::guests filemapro::the_default_host_matches_windows)
///
/// 篩型で絞らない: 大きさはどの値でも (選ぶだけ)
#[must_use]
pub fn held(ctx: &Ctx<'_, '_, Kernel32>, path: &FoldedPath) -> Option<u32> {
    let dll = ctx.dll();
    let mut largest = dll.mappings.largest_on(path);
    for read in dll.section_reads.values() {
        if read.path.as_ref() == Some(path) {
            largest = largest.max(Some(read.len));
        }
    }
    largest
}

/// 記憶域で `from` のファイルを `to` へ移した (`None` なら消した)。写像はファイルに付いていき、置き換わった `to` のファイルの写像は離れる。
///
/// # 契約
/// - 後: `from` を裏にする写像の裏の道筋は `to`。前に `to` を裏にしていた写像 (`from` と違うとき) は中身を保ってファイルから離れる (guest/filemapro.golden の move・replace・delete の still) @test(sake::guests filemapro::the_default_host_matches_windows)
/// - 変える: ctx
pub fn follow_move(ctx: &mut Ctx<'_, '_, Kernel32>, from: &FoldedPath, to: Option<&FoldedPath>) {
    let dll = ctx.dll_mut();
    for section in dll.mappings.sections.values_mut() {
        relink(&mut section.file, from, to);
    }
    for read in dll.section_reads.values_mut() {
        relink(&mut read.path, from, to);
    }
}

/// `from` のファイルを `to` へ移した (`None` なら消した) 後の、写像の裏の道筋 `file` を直す。
///
/// # 契約
/// - 後: `from` は `to` に、`from` と違う `to` は `None` (置き換わった) になり、他は変わらない @test(sake::guests filemapro::the_default_host_matches_windows)
/// - 変える: file
fn relink(file: &mut Option<FoldedPath>, from: &FoldedPath, to: Option<&FoldedPath>) {
    if file.as_ref() == Some(from) {
        *file = to.cloned();
    } else if file.as_ref() == to {
        *file = None;
    }
}

#[cfg(kani)]
mod proofs;

#[cfg(test)]
mod tests {
    use super::inside;

    /// 実体の外は書かず、終わりをまたぐ書き込みは中だけを書く。
    #[test]
    fn only_the_bytes_inside_the_section_are_written() {
        let data = [1, 2, 3, 4];
        assert_eq!(inside(0x1000, 0, &data), Some(&data[..]));
        assert_eq!(inside(0x1000, 0xFFC, &data), Some(&data[..]));
        assert_eq!(inside(0x1000, 0xFFE, &data), Some(&data[..2]));
        assert_eq!(inside(0x1000, 0x1000, &data), None);
        assert_eq!(inside(0x1000, u64::MAX, &data), None);
    }
}
