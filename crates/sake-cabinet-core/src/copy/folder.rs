//! まとまりの中身を読み、展開して、書き先へ書く。
//!
//! 出力の置き場には直前に展開したブロックが残る。同じブロックの中のファイルは読み直さず、前のブロックや別のまとまりを指せば
//! まとまりの初めから読み直す。MSZIP の一致は出力の置き場を 32 KiB の窓として指すので、辞書は置き場の今の中身である。

use super::entries::{FROM_PREVIOUS_TO_NEXT, TO_NEXT};
use super::{Act, Buffers, Call, DECRYPT, Fault, Folder, Job, Load, Method, Phase, Refusal, Reply, Room, long, word};
use crate::block::{self, Unpacker};
use crate::lzx::Lzx;

/// 出力の置き場の大きさ。
const OUTPUT: u32 = 0x8000;

impl Job {
    /// 今のファイルの残りを書く。要るブロックが置き場に無ければ読む。
    pub(super) fn pour(&mut self, buffers: &Buffers) -> Act {
        if self.entry.left == 0 {
            return self.close_entry();
        }
        let wanted = self.entry.offset;
        let number = self.physical(self.entry.folder);
        let Some(folder) = self.folder.filter(|folder| folder.number == number && wanted >= folder.start) else {
            return self.load_folder();
        };
        let within = wanted.saturating_sub(folder.start);
        if within >= folder.len {
            return self.next_block(buffers);
        }
        let count = self.entry.left.min(folder.len.saturating_sub(within));
        let Some(output) = buffers.work.get(1).copied() else {
            return self.fail(Fault::Decompress);
        };
        self.entry.offset = wanted.saturating_add(count);
        self.entry.left = self.entry.left.saturating_sub(count);
        self.entry.writing = count;
        let file = self.entry.target;
        self.call(Phase::Written, Vec::new(), Call::Write { file, at: output.wrapping_add(within), len: count }, Vec::new())
    }

    /// 書いた。
    pub(super) fn written(&mut self, buffers: &Buffers, reply: Reply<'_>) -> Act {
        if reply.value != self.entry.writing {
            return self.fail(Fault::Target);
        }
        self.pour(buffers)
    }

    /// 次のファイルのまとまりを読み始める。
    fn load_folder(&mut self) -> Act {
        let number = self.physical(self.entry.folder);
        let step = 8_u32.saturating_add(u32::from(self.cabinet.folder_reserve));
        let Some(at) = step.checked_mul(u32::from(number)).and_then(|offset| offset.checked_add(self.cabinet.folder_table)) else {
            return self.fail(Fault::Corrupt);
        };
        self.folder = Some(Folder { number, start: 0, len: 0, data: 0, kind: 0 });
        self.held = 0;
        self.pieces = 0;
        let file = self.contents();
        self.seek(Phase::FolderSought, file, at, 0)
    }

    /// まとまりの見出しの位置へ動いた。
    pub(super) fn folder_sought(&mut self, buffers: &Buffers, reply: Reply<'_>) -> Act {
        self.folder_header(buffers, reply, Phase::FolderRead)
    }

    /// 動いた先のまとまりの見出しを読む。
    pub(super) fn folder_header(&mut self, buffers: &Buffers, reply: Reply<'_>, next: Phase) -> Act {
        if reply.value == u32::MAX {
            return self.fail(Fault::Corrupt);
        }
        let file = self.contents();
        let size = 8_u32.saturating_add(u32::from(self.cabinet.folder_reserve));
        self.read(next, file, buffers.folder_at, size)
    }

    /// まとまりの見出しを読んだ。
    pub(super) fn folder_read(&mut self, reply: Reply<'_>) -> Act {
        let size = 8_u32.saturating_add(u32::from(self.cabinet.folder_reserve));
        let Some([d0, d1, d2, d3, _, _, k0, k1]) = reply.exactly(size).and_then(|bytes| <[u8; 8]>::try_from(bytes.get(..8)?).ok()) else {
            return self.fail(Fault::Corrupt);
        };
        let Some(folder) = self.folder.as_mut() else {
            return self.fail(Fault::Corrupt);
        };
        folder.data = u32::from_le_bytes([d0, d1, d2, d3]);
        folder.kind = u16::from_le_bytes([k0, k1]);
        let data = folder.data;
        // まとまりの初めから読むので、展開の状態も作り直す。
        self.lzx = match self.method() {
            Some(Ok(Method::Lzx { window })) => Lzx::new(u32::from(window)),
            _ => None,
        };
        let file = self.contents();
        self.seek(Phase::DataSought, file, data, 0)
    }

    /// 中身の位置へ動いた。作業の置き場を方式に合わせる。
    pub(super) fn data_sought(&mut self, buffers: &mut Buffers, reply: Reply<'_>) -> Act {
        if reply.value == u32::MAX {
            return self.fail(Fault::Corrupt);
        }
        let method = self.method();
        if matches!(method, Some(Ok(method)) if Some(method) == buffers.method) && buffers.kind == self.folder.map(|folder| folder.kind) {
            return self.unlock_folder(buffers);
        }
        self.work_freed(buffers)
    }

    /// まとまりの圧縮の方式。
    fn method(&self) -> Option<Result<Method, Refusal>> {
        match self.folder?.kind & 0x000f {
            0 => Some(Ok(Method::Stored)),
            1 => Some(Ok(Method::MsZip)),
            2 => Some(Err(Refusal::Quantum)),
            3 => {
                let [_, window] = self.folder?.kind.to_le_bytes();
                Some(Ok(Method::Lzx { window }))
            }
            _ => None,
        }
    }

    /// 前の方式の置き場を一つずつ返し、返し終えたら新しい方式の置き場を得る。
    pub(super) fn work_freed(&mut self, buffers: &mut Buffers) -> Act {
        buffers.method = None;
        if !buffers.work.is_empty() {
            let at = buffers.work.remove(0);
            return self.call(Phase::WorkFreed, Vec::new(), Call::Free { at }, Vec::new());
        }
        match self.method() {
            Some(Ok(method)) => self.next_room(buffers, method),
            Some(Err(refusal)) => Act::Refused(refusal),
            None => self.fail(Fault::Compression),
        }
    }

    /// 次の作業の置き場を得る。
    fn next_room(&mut self, buffers: &mut Buffers, method: Method) -> Act {
        match method.room(buffers.work.len()) {
            Room::Alloc(size) => self.call(Phase::WorkAllocated, Vec::new(), Call::Alloc { size }, Vec::new()),
            Room::Ready => {
                buffers.method = Some(method);
                buffers.kind = self.folder.map(|folder| folder.kind);
                self.unlock_folder(buffers)
            }
            Room::BadWindow => self.window_given_back(buffers),
        }
    }

    /// 窓の大きさが扱えないので、得た分を返してから失敗にする。
    pub(super) fn window_given_back(&mut self, buffers: &mut Buffers) -> Act {
        if buffers.work.is_empty() {
            return self.fail(Fault::Decompress);
        }
        let at = buffers.work.remove(0);
        self.call(Phase::WindowGivenBack, Vec::new(), Call::Free { at }, Vec::new())
    }

    /// 作業の置き場を得た。
    pub(super) fn work_allocated(&mut self, buffers: &mut Buffers, reply: Reply<'_>) -> Act {
        if reply.value == 0 {
            return self.work_given_back(buffers);
        }
        buffers.work.push(reply.value);
        match self.method() {
            Some(Ok(method)) => self.next_room(buffers, method),
            _ => self.fail(Fault::Compression),
        }
    }

    /// 得られなかったので、得た分を返してから失敗にする。
    pub(super) fn work_given_back(&mut self, buffers: &mut Buffers) -> Act {
        if buffers.work.is_empty() {
            return self.fail(Fault::Alloc);
        }
        let at = buffers.work.remove(0);
        self.call(Phase::WorkGivenBack, Vec::new(), Call::Free { at }, Vec::new())
    }

    /// 復号の関数に新しいまとまりを知らせる (fdidtNEW_FOLDER)。
    pub(super) fn unlock_folder(&mut self, buffers: &Buffers) -> Act {
        if !self.order.decrypt {
            return self.next_block(buffers);
        }
        let reserve = u16::from(self.cabinet.folder_reserve);
        let at = if reserve == 0 { 0 } else { buffers.folder_at.wrapping_add(8) };
        let stores = vec![
            long(self.at(DECRYPT), 1),
            long(self.at(DECRYPT + 4), self.order.user),
            long(self.at(DECRYPT + 8), at),
            word(self.at(DECRYPT + 12), reserve),
            word(self.at(DECRYPT + 14), self.entry.folder),
        ];
        self.call(Phase::FolderUnlocked, stores, Call::Decrypt, Vec::new())
    }

    /// 復号の関数がまとまりを受けた。
    pub(super) fn folder_unlocked(&mut self, buffers: &Buffers, reply: Reply<'_>) -> Act {
        if reply.value == u32::MAX {
            return self.fail(Fault::Abort);
        }
        self.next_block(buffers)
    }

    /// 次のブロックの見出しを読む。まとまりのブロックの数は確かめず、続くバイトを次のブロックとして読む。
    fn next_block(&mut self, buffers: &Buffers) -> Act {
        let file = self.contents();
        let size = 8_u32.saturating_add(u32::from(self.cabinet.data_reserve));
        self.read(Phase::BlockHeader, file, buffers.data_at, size)
    }

    /// ブロックの見出しを読んだ。中身を入力の置き場へ読む。
    pub(super) fn block_header(&mut self, buffers: &Buffers, reply: Reply<'_>) -> Act {
        let size = 8_u32.saturating_add(u32::from(self.cabinet.data_reserve));
        // 書庫の終わりがブロックの境で、ファイルが次の書庫へ続く。
        if reply.value == 0 && self.continues() && matches!(self.entry.folder, TO_NEXT | FROM_PREVIOUS_TO_NEXT) {
            return self.leave();
        }
        let Some(bytes) = reply.exactly(size) else {
            return self.fail(Fault::Corrupt);
        };
        self.block = bytes.to_vec();
        let (Some(packed), Some(&input), Some(&output)) = (block::packed(bytes), buffers.work.first(), buffers.work.get(1)) else {
            return self.fail(Fault::Corrupt);
        };
        // 圧縮後の大きさの上限は入力の置き場の大きさ (無圧縮は 0x8000、MSZIP は 0x800c、LZX は 0x9804)。
        let whole = self.held.saturating_add(packed);
        if buffers.method.is_none_or(|method| !matches!(method.room(0), Room::Alloc(room) if whole <= room)) {
            return self.fail(Fault::Corrupt);
        }
        let file = self.contents();
        let at = input.wrapping_add(self.held);
        let loads = vec![Load { at: input, len: whole }, Load { at: output, len: OUTPUT }];
        self.call(Phase::BlockData, Vec::new(), Call::Read { file, at, len: packed }, loads)
    }

    /// 中身を読んだ。検査の数を確かめ、復号してから展開する。
    pub(super) fn block_data(&mut self, buffers: &Buffers, reply: Reply<'_>) -> Act {
        let data = reply.part(0);
        let Some(piece) = usize::try_from(self.held).ok().and_then(|held| data.get(held..)) else {
            return self.fail(Fault::Corrupt);
        };
        if block::packed(&self.block) != Some(reply.value) || !block::sum_matches(&self.block, piece) {
            return self.fail(Fault::Corrupt);
        }
        if self.order.decrypt {
            return self.unlock_block(buffers, reply.value);
        }
        self.whole(buffers, data, reply.part(1), reply.value)
    }

    /// 復号の関数にブロックを渡す (fdidtDECRYPT)。
    fn unlock_block(&mut self, buffers: &Buffers, packed: u32) -> Act {
        let reserve = u16::from(self.cabinet.data_reserve);
        let at = if reserve == 0 { 0 } else { buffers.data_at.wrapping_add(8) };
        let (Some(&input), Some(&output), Ok(count)) = (buffers.work.first(), buffers.work.get(1), u16::try_from(packed)) else {
            return self.fail(Fault::Corrupt);
        };
        let split = block::unpacked(&self.block) == Some(0);
        let whole = self.held.saturating_add(packed);
        let stores = vec![
            long(self.at(DECRYPT), 2),
            long(self.at(DECRYPT + 4), self.order.user),
            long(self.at(DECRYPT + 8), at),
            word(self.at(DECRYPT + 12), reserve),
            long(self.at(DECRYPT + 16), input.wrapping_add(self.held)),
            word(self.at(DECRYPT + 20), count),
            long(self.at(DECRYPT + 24), u32::from(split)),
            word(self.at(DECRYPT + 28), 0),
        ];
        let loads = vec![Load { at: input, len: whole }, Load { at: output, len: OUTPUT }];
        self.call(Phase::BlockUnlocked, stores, Call::Decrypt, loads)
    }

    /// 復号の関数がブロックを直した。
    pub(super) fn block_unlocked(&mut self, buffers: &Buffers, reply: Reply<'_>) -> Act {
        if reply.value == u32::MAX {
            return self.fail(Fault::Abort);
        }
        let Some(packed) = block::packed(&self.block) else {
            return self.fail(Fault::Corrupt);
        };
        self.whole(buffers, reply.part(0), reply.part(1), packed)
    }

    /// 読んだ部分を含むブロックを、切れていれば次の書庫の続きと合わせ、揃っていれば展開する。
    fn whole(&mut self, buffers: &Buffers, data: &[u8], window: &[u8], packed: u32) -> Act {
        if self.pieces >= 2 {
            return self.fail(Fault::Decompress);
        }
        if block::unpacked(&self.block) == Some(0) && self.continues() {
            return self.split(buffers, packed);
        }
        if !self.order.decrypt && buffers.method == Some(Method::MsZip) && !data.starts_with(b"CK") {
            return self.fail(Fault::Corrupt);
        }
        self.held = 0;
        self.pieces = 0;
        self.expand(buffers, data, window)
    }

    /// 展開して出力の置き場へ書き、続きを書く。
    fn expand(&mut self, buffers: &Buffers, data: &[u8], window: &[u8]) -> Act {
        let (Some(unpacked), Some(method), Some(&output)) = (block::unpacked(&self.block), buffers.method, buffers.work.get(1)) else {
            return self.fail(Fault::Corrupt);
        };
        if unpacked == 0 {
            return self.fail(Fault::Corrupt);
        }
        let unpacker = match method {
            Method::Stored => Some(Unpacker::Stored),
            Method::MsZip => Some(Unpacker::MsZip { window }),
            Method::Lzx { .. } => self.lzx.as_mut().map(Unpacker::Lzx),
        };
        let Some(plain) = unpacker.and_then(|unpacker| block::expand(unpacker, data, unpacked)) else {
            return self.fail(Fault::Decompress);
        };
        if let Some(folder) = self.folder.as_mut() {
            folder.start = folder.start.saturating_add(folder.len);
            folder.len = unpacked;
        }
        let act = self.pour(buffers);
        match act {
            Act::Call { mut stores, call, loads } => {
                stores.insert(0, super::Store { at: output, bytes: plain });
                Act::Call { stores, call, loads }
            }
            end @ (Act::Done { .. } | Act::Refused(_)) => end,
        }
    }
}
