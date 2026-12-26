//! PE のファイルの資源を書き直す (`EndUpdateResource`)。
//!
//! 資源の節は名前が `.rsrc` の節で、無ければ名前が `.reloc` の節の前 (それも無ければ末尾) に足す。節の大きさが変わると
//! 後ろの節の位置をずらし、名前が `.reloc` の節と、デバッグのディレクトリの指す先を直す。節の表が見出しに収まらなければ
//! 見出しを広げる。末尾の後ろの中身は、デバッグの項目が指すところから後だけを残す。規則は guest/upres.golden。

mod headers;
mod tree;

pub use tree::{Leaf, PADDING, ResourceId, Tree};

use sake_mem::guest::host_len;
use sake_num::{Absent, OrAbsent as _};

use crate::resources::resources;
use crate::{Defect, MAX_IMAGE, PeError, u32_at};
use headers::{Headers, Section};

/// PE のファイル `file` の資源の表と内容。
///
/// # 契約
/// - 拒む: PE でないか、壊れた見出しや資源のディレクトリなら、その理由
pub fn read(file: &[u8]) -> Result<Tree, PeError> {
    let headers = Headers::parse(file)?;
    let mut tree = Tree::default();
    let (rva, len) = headers.directory(headers::RESOURCE);
    if rva == 0 || len == 0 {
        return Ok(tree);
    }
    let image = headers.map(file)?;
    let table = resources(&image, rva, len)?;
    let bad = PeError::Malformed(Defect::Resource);
    for ((kind, name), languages) in table.all() {
        for data in languages {
            let codepage = data.entry.checked_add(8).and_then(|at| u32_at(&image, host_len(at))).ok_or(bad)?;
            let start = host_len(data.rva);
            let end = start.checked_add(host_len(data.size)).ok_or(bad)?;
            let bytes = image.get(start..end).ok_or(bad)?;
            tree.set(ResourceId { kind: kind.clone(), name: name.clone(), language: data.language }, Leaf { codepage, data: bytes.to_vec() });
        }
    }
    Ok(tree)
}

/// ファイル `file` の資源を `tree` にしたもの。
///
/// # 契約
/// - 拒む: PE でないか壊れた見出し、書き直した形が 32 ビットに収まらないなら、その理由
pub fn rewrite(file: &[u8], tree: &Tree) -> Result<Vec<u8>, PeError> {
    let old = Headers::parse(file)?;
    let big = PeError::Malformed(Defect::ImageSize);
    let found = old.position(b".rsrc");
    let index = found.or_else(|| old.position(b".reloc")).absent(Absent::NotFound, old.sections.len());
    let mut new = old.clone();
    let (old_span, old_raw, address, raw_at) = if let Some(section) = found.and_then(|at| old.sections.get(at)) {
        (old.aligned_span(section).ok_or(big)?, section.raw_size, section.address, section.raw_at)
    } else {
        let (address, raw_at) = old.vacancy(index).ok_or(big)?;
        (0, 0, address, raw_at)
    };
    let mut bytes = tree.serialize(address).ok_or(big)?;
    let size = u32::try_from(bytes.len()).map_err(|_| big)?;
    let raw = old.file_aligned(size).ok_or(big)?;
    if size > MAX_IMAGE {
        return Err(big);
    }
    let padding = host_len(raw).checked_sub(bytes.len()).ok_or(big)?;
    tree::pad(&mut bytes, padding);
    let kept = found.and_then(|at| old.sections.get(at)).copied();
    let section = Section { address, virtual_size: size, raw_size: raw, raw_at, ..kept.absent(Absent::NotFound, Section::resource()) };
    if found.is_some() {
        *new.sections.get_mut(index).ok_or(big)? = section;
    } else {
        new.sections.insert(index, section);
    }
    let grown = Change { old: old_span, new: new.aligned_span(&section).ok_or(big)? };
    let raw_change = Change { old: old_raw, new: raw };
    let header_change = Change { old: old.size_of_headers, new: new.header_room().ok_or(big)? };
    new.size_of_headers = header_change.new;
    for (at, moved) in new.sections.iter_mut().enumerate() {
        if at > index {
            moved.address = grown.shift(moved.address).ok_or(big)?;
            if moved.raw_at != 0 {
                moved.raw_at = raw_change.shift(moved.raw_at).ok_or(big)?;
            }
        }
        if moved.raw_at != 0 {
            moved.raw_at = header_change.shift(moved.raw_at).ok_or(big)?;
        }
    }
    new.initialized_data = raw_change.shift(new.initialized_data).ok_or(big)?;
    new.set_directory(headers::RESOURCE, (address, size)).ok_or(PeError::Malformed(Defect::Directory))?;
    let moves = Moves::of(&old, &new, index, found.is_some());
    moves.relocation_directory(&old, &mut new);
    new.size_of_image = new.image_end().ok_or(big)?;
    let debug = debug::Debug::of(file, &old, raw_at);
    compose(file, &old, &new, index, &bytes, debug, &moves)
}

mod debug;

/// 大きさや位置の変わり方。
#[derive(Clone, Copy)]
struct Change {
    old: u32,
    new: u32,
}

impl Change {
    fn shift(self, value: u32) -> Option<u32> {
        value.checked_add(self.new)?.checked_sub(self.old)
    }
}

/// 書き直しで動いた節。
struct Moves {
    /// (前の節、後の節)。
    pairs: Vec<(Section, Section)>,
}

impl Moves {
    fn of(old: &Headers, new: &Headers, index: usize, replaced: bool) -> Moves {
        let mut pairs = Vec::new();
        for (at, before) in old.sections.iter().enumerate() {
            let shifted = if !replaced && at >= index { at.checked_add(1) } else { Some(at) };
            if let Some(after) = shifted.and_then(|at| new.sections.get(at)) {
                pairs.push((*before, *after));
            }
        }
        Moves { pairs }
    }

    /// 番地 `rva` を含む節が動いた後の番地。
    fn address(&self, rva: u32) -> Option<u32> {
        for (before, after) in &self.pairs {
            if before.holds(rva) {
                return rva.checked_sub(before.address)?.checked_add(after.address);
            }
        }
        None
    }

    /// ファイルの位置 `at` を含む節が動いた後の位置。
    fn position(&self, at: u32) -> Option<u32> {
        for (before, after) in &self.pairs {
            if before.keeps(at) {
                return at.checked_sub(before.raw_at)?.checked_add(after.raw_at);
            }
        }
        None
    }

    /// `.reloc` の節が動けば、再配置のディレクトリを移す (ディレクトリが無ければ節の先頭を指させる)。
    fn relocation_directory(&self, old: &Headers, new: &mut Headers) {
        let Some(at) = old.position(b".reloc") else { return };
        let Some(before) = old.sections.get(at) else { return };
        for (from, after) in &self.pairs {
            if from.address == before.address && after.address != from.address {
                let (rva, len) = old.directory(headers::RELOC);
                let moved = if from.holds(rva) { rva.checked_sub(from.address).and_then(|offset| offset.checked_add(after.address)) } else { (rva == 0).then_some(after.address) };
                if let Some(moved) = moved {
                    new.set_directory(headers::RELOC, (moved, len));
                }
            }
        }
    }
}

/// 新しい見出しと節の中身、残す末尾の中身を並べる。
fn compose(file: &[u8], old: &Headers, new: &Headers, index: usize, resource: &[u8], debug: debug::Debug, moves: &Moves) -> Result<Vec<u8>, PeError> {
    let big = PeError::Malformed(Defect::ImageSize);
    let mut end = new.size_of_headers;
    for section in &new.sections {
        if section.raw_size != 0 {
            end = end.max(section.raw_at.checked_add(section.raw_size).ok_or(big)?);
        }
    }
    if end > MAX_IMAGE {
        return Err(big);
    }
    let mut out = vec![0u8; host_len(end)];
    let head = file.get(..host_len(old.size_of_headers).min(file.len())).ok_or(big)?;
    out.get_mut(..head.len()).ok_or(big)?.copy_from_slice(head);
    for (at, section) in new.sections.iter().enumerate() {
        let start = host_len(section.raw_at);
        let target = start.checked_add(host_len(section.raw_size)).and_then(|stop| out.get_mut(start..stop));
        if at == index {
            target.ok_or(big)?.copy_from_slice(resource);
        }
    }
    for (before, after) in &moves.pairs {
        let is_resource = new.sections.get(index).is_some_and(|section| section.address == after.address);
        if is_resource || before.raw_size == 0 {
            continue;
        }
        let start = host_len(before.raw_at).min(file.len());
        let stop = start.saturating_add(host_len(before.raw_size)).min(file.len());
        let source = file.get(start..stop).ok_or(big)?;
        let to = host_len(after.raw_at);
        out.get_mut(to..to.saturating_add(source.len())).ok_or(big)?.copy_from_slice(source);
    }
    new.write(&mut out).ok_or(big)?;
    debug.finish(file, &mut out, new, moves).ok_or(big)?;
    Ok(out)
}
