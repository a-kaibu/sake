//! 外す節と、それが動かす欄。
//!
//! 資源の表を全て持つ節と `.debug` の節は位置と大きさを 0 にする。その後ろへ置かれる再配置の節は番地と位置を 0 にする。

use sake_num::{Absent, OrAbsent as _};

use super::Level;
use super::headers::{Directory, Headers, OPTIONAL, RELOCATION, RESOURCE, SECTION, SECURITY, Section};

/// 外す節の決まり。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct Strip {
    level: Level,
    /// 見出しの大きさの欄を 0 にするか。
    shrinks: bool,
    /// 動く再配置の節の番号。
    relocated: Option<usize>,
}

/// `bytes` の `from` から `length` バイトを 0 にする。
fn clear(bytes: &mut [u8], from: usize, length: usize) {
    if let Some(field) = bytes.get_mut(from..from.saturating_add(length)) {
        field.fill(0);
    }
}

impl Strip {
    pub(super) fn of(image: &Headers<'_>, level: Level) -> Self {
        let debug = !level.debug() && image.sections.iter().any(Section::is_debug);
        let relocation = image.directory(RELOCATION);
        let after_resources = !level.resources() && relocation.rva > image.directory(RESOURCE).rva;
        let after_debug = !level.debug() && image.sections.iter().any(|s| s.is_debug() && s.virtual_address < relocation.rva);
        // 同じ番地を持つ節が重なれば、表の後ろの節。
        let relocated = (after_resources || after_debug).then(|| image.sections.iter().rposition(|s| s.holds(relocation))).flatten();
        Self { level, shrinks: !level.resources() || debug, relocated }
    }

    /// 節 `section` が、外す資源の表を全て持つか。
    fn resource(&self, resources: Directory, section: &Section) -> bool {
        !self.level.resources() && section.holds(resources)
    }

    /// 節 `section` の中身を呼ばないか。資源の表を持つ節は、表の外を呼ぶ。
    pub(super) fn drops(&self, image: &Headers<'_>, section: &Section) -> bool {
        !self.level.debug() && section.is_debug() && !self.resource(image.directory(RESOURCE), section)
    }

    /// `PE` の見出しの写し。
    pub(super) fn nt(&self, image: &Headers<'_>) -> Vec<u8> {
        let start = usize::try_from(image.lfanew).ok();
        let mut out = start.and_then(|start| image.file.get(start..start.saturating_add(image.nt_length))).absent(Absent::PastEnd, &[]).to_vec();
        let directory = |index: u32| OPTIONAL.saturating_add(image.directories()).saturating_add(usize::try_from(index).ok().absent(Absent::OutOfRange, 0).saturating_mul(8));
        clear(&mut out, OPTIONAL.saturating_add(64), 4);
        clear(&mut out, directory(SECURITY), 8);
        if !self.level.resources() {
            clear(&mut out, directory(RESOURCE), 8);
        }
        if self.shrinks {
            clear(&mut out, OPTIONAL.saturating_add(8), 4);
            clear(&mut out, OPTIONAL.saturating_add(56), 4);
        }
        if self.relocated.is_some() {
            clear(&mut out, directory(RELOCATION), 4);
        }
        out
    }

    /// 節の表の写し。
    pub(super) fn table(&self, image: &Headers<'_>) -> Vec<u8> {
        let length = image.sections.len().saturating_mul(SECTION);
        let mut out = image.file.get(image.table..image.table.saturating_add(length)).absent(Absent::PastEnd, &[]).to_vec();
        let resources = image.directory(RESOURCE);
        for (index, (entry, section)) in out.as_chunks_mut::<SECTION>().0.iter_mut().zip(&image.sections).enumerate() {
            if self.resource(resources, section) || (!self.level.debug() && section.is_debug()) {
                clear(entry, 8, 16);
            }
            if self.relocated == Some(index) {
                clear(entry, 12, 4);
                clear(entry, 20, 4);
            }
        }
        out
    }
}
