//! デバッグのディレクトリ。項目の指すファイルの位置が資源の節より後ろなら、指すところから末尾までを節の後ろに
//! 写し、項目をそこへ向ける。

use sake_mem::guest::host_len;
use sake_num::{Absent, OrAbsent as _};

use super::Moves;
use super::headers::{DEBUG, Headers, put};
use crate::u32_at;

/// IMAGE_DEBUG_DIRECTORY のバイト数。
const ENTRY: u32 = 28;
/// PointerToRawData の位置。
const POINTER: u32 = 24;

/// 書き直す前のデバッグのディレクトリ。データディレクトリの番地と項目の AddressOfRawData は変えない。
pub(super) struct Debug {
    /// 項目ごとの (ファイルの位置、PointerToRawData)。
    entries: Vec<(u32, u32)>,
    /// 末尾の後ろへ写すはじめの位置。
    tail: Option<u32>,
}

impl Debug {
    /// `boundary` は書き直す前の資源の節のファイルの終わり。
    pub(super) fn of(file: &[u8], old: &Headers, boundary: u32) -> Debug {
        let (rva, len) = old.directory(DEBUG);
        let mut entries = Vec::new();
        let mut tail: Option<u32> = None;
        for index in 0..len / ENTRY {
            let Some(at) = index.checked_mul(ENTRY).and_then(|offset| rva.checked_add(offset)).and_then(|at| old.file_position(at)) else { break };
            let word = |offset: u32| at.checked_add(offset).and_then(|at| u32_at(file, host_len(at)));
            let Some(pointer) = word(POINTER) else { break };
            entries.push((at, pointer));
            if pointer >= boundary && host_len(pointer) < file.len() {
                tail = Some(tail.map_or(pointer, |first| first.min(pointer)));
            }
        }
        Debug { entries, tail }
    }

    /// 末尾の中身を写し、項目の位置を移した先へ向ける。
    pub(super) fn finish(&self, file: &[u8], out: &mut Vec<u8>, moves: &Moves) -> Option<()> {
        let end = u32::try_from(out.len()).ok()?;
        if let Some(tail) = self.tail {
            out.extend_from_slice(file.get(host_len(tail)..)?);
        }
        for (at, pointer) in &self.entries {
            let at = moves.position(*at).absent(Absent::NotFound, *at);
            let pointer = match self.tail {
                Some(tail) if *pointer >= tail => pointer.checked_sub(tail)?.checked_add(end)?,
                Some(_) | None => moves.position(*pointer).absent(Absent::NotFound, *pointer),
            };
            put(out, host_len(at.checked_add(POINTER)?), &pointer.to_le_bytes())?;
        }
        Some(())
    }
}
