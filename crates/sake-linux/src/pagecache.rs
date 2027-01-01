//! ファイルを映す `MAP_SHARED` の内容。ファイルごとに一つで、映すプロセスの全てが同じページを見る。
//! 書いたページはファイルへ戻し、ファイルの変更は内容へ入れる ([`PageCache::sync`])。

use std::ops::Range;

use sake_files::{FileId, Files, Watched};
use sake_files::store::Store;
use sake_guestmem::region::Region;
use sake_num::len64;
use sake_ordered::{BTreeMap, BTreeSet};
use sake_process::space::{Object, PAGE_BYTES, Space, Spaces, page_down, page_up};

use crate::end::{End, state};
use crate::mman::{Opened, Written};
use crate::run::{Memories, broken};

/// 一度にファイルから入れるバイト数。
const CHUNK: u64 = 16 * PAGE_BYTES;

/// 一つのファイルの内容。
#[derive(Debug)]
struct Cached {
    watched: Watched,
    object: u32,
    /// 対応づけたことのあるファイルの中の位置の範囲。この中だけを、ファイルと揃える。
    span: Range<u64>,
}

/// 映しているファイルの内容の全て。
#[derive(Debug, Default)]
pub(crate) struct PageCache {
    files: BTreeMap<FileId, Cached>,
    /// これまでに作った内容の数。
    made: u32,
}

/// ファイルの `range` の内容を、内容 `object` へ入れる。ファイルの終わりより後は 0。
fn load<S: Store, R: Region>(files: &mut Files<S>, spaces: &mut Spaces<R>, file: FileId, (object, range): (u32, Range<u64>)) -> Result<(), End> {
    let mut at = range.start;
    let mut buffer = Vec::new();
    while at < range.end {
        let length = usize::try_from(range.end.saturating_sub(at).min(CHUNK)).map_err(|_| state("入れる長さ"))?;
        buffer.clear();
        buffer.resize(length, 0);
        let mut done = 0;
        while let Some(rest) = buffer.get_mut(done..).filter(|rest| !rest.is_empty()) {
            let count = files.contents(file, at.saturating_add(len64(done)), rest).map_err(broken)?;
            if count == 0 {
                break;
            }
            done = done.saturating_add(count);
        }
        spaces.write_sparse(Object::File(object), at, &buffer)?;
        at = at.saturating_add(len64(length));
    }
    Ok(())
}

impl PageCache {
    /// ファイル `file` の、位置 `part` を対応づける。内容を持つものの番号と、ファイルの長さ。
    ///
    /// # 契約
    /// - 前: `part` はページの境で始まる @caller
    /// - 拒む: ファイルの層か kome の失敗なら `End`
    /// - 後: 内容の `part` はファイルの今の内容 @test(file_mappings_match_linux)
    pub(crate) fn open<S: Store, R: Region>(&mut self, files: &mut Files<S>, space: &mut Space<R>, (file, part): (FileId, Range<u64>)) -> Result<(u32, u64), End> {
        let length = files.length(file).map_err(broken)?;
        let cached = match self.files.get_mut(&file) {
            Some(cached) => cached,
            None => {
                let object = self.made;
                self.made = self.made.wrapping_add(1);
                space.open_sparse(Object::File(object), page_down(u64::MAX));
                let watched = files.watch(file).map_err(broken)?;
                self.files.entry(file).or_insert(Cached { watched, object, span: part.start..part.start })
            }
        };
        cached.span = cached.span.start.min(part.start)..cached.span.end.max(part.end);
        let object = cached.object;
        let held = part.start..part.end.min(page_up(length));
        load(files, space.all(), file, (object, held))?;
        Ok((object, length))
    }

    /// ファイルの変わった所を内容へ入れ、書いたページをファイルへ戻し、長さの変わった対応づけを置き直す。`after` は戻した後のページ。
    ///
    /// 命令の書いた内容は、その命令の後すぐ (ファイルが変わる前) に戻すので、先に入れても失わない。
    ///
    /// # 契約
    /// - 拒む: ファイルの層か kome の失敗なら `End`
    /// - 後: 内容と、ファイルと、各プロセスの見るページは同じ @test(file_mappings_match_linux)
    pub(crate) fn sync<S: Store, R: Region>(&mut self, memories: &mut Memories<'_, R>, files: &mut Files<S>, after: Opened) -> Result<(), End> {
        if self.files.is_empty() {
            return Ok(());
        }
        let mut lengths = Vec::new();
        for (file, cached) in &self.files {
            let length = files.length(*file).map_err(broken)?;
            if let Some(changed) = files.changes(&cached.watched) {
                let end = page_up(changed.end).min(cached.span.end);
                load(files, memories.spaces, *file, (cached.object, page_down(changed.start).max(cached.span.start)..end))?;
            }
            lengths.push((cached.object, length));
        }
        for written in memories.take_written(after)? {
            self.put_back(memories.spaces, files, written)?;
        }
        memories.resize_views(&lengths)
    }

    /// 書いたページ `written` をファイルへ戻す。
    fn put_back<S: Store, R: Region>(&mut self, spaces: &Spaces<R>, files: &mut Files<S>, Written { object, offset }: Written) -> Result<(), End> {
        let Some((file, cached)) = self.files.iter().find(|(_, cached)| cached.object == object) else { return Ok(()) };
        if offset >= files.length(*file).map_err(broken)? {
            return Ok(());
        }
        let mut page = vec![0; usize::try_from(PAGE_BYTES).map_err(|_| state("ページの大きさ"))?];
        spaces.read_sparse(Object::File(object), offset, &mut page)?;
        files.put_back(&cached.watched, offset, &page).map_err(broken)
    }

    /// どのプロセスも映していないファイルの内容を手放す。
    ///
    /// # 契約
    /// - 拒む: ファイルの層か kome の失敗なら `End`
    /// - 後: 残るのは映しているファイルの内容だけ @test(file_mappings_match_linux)
    pub(crate) fn release<S: Store, R: Region>(&mut self, memories: &mut Memories<'_, R>, files: &mut Files<S>) -> Result<(), End> {
        if self.files.is_empty() {
            return Ok(());
        }
        let live: BTreeSet<u32> = memories.layouts.values().flat_map(crate::mman::Layout::viewed).collect();
        let mut dead = Vec::new();
        for (file, cached) in &self.files {
            if !live.contains(&cached.object) {
                dead.push(*file);
            }
        }
        for file in dead {
            let Some(cached) = self.files.remove(&file) else { continue };
            memories.spaces.discard_sparse(Object::File(cached.object))?;
            files.unwatch(cached.watched).map_err(broken)?;
        }
        Ok(())
    }
}
