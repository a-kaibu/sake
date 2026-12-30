//! まとまりの中身を読み、展開して、書き先へ書く。
//!
//! 出力の置き場には直前に展開したブロックが残る。同じブロックの中のファイルは読み直さず、前のブロックや別のまとまりを指せば
//! まとまりの初めから読み直す。MSZIP の一致は出力の置き場を 32 KiB の窓として指すので、辞書は置き場の今の中身である。

use super::{Act, Buffers, Call, Decrypt, Fault, Folder, Job, Method, Phase, Refusal, Reply, Room, long, word};
use crate::lzx::Lzx;

mod blocks;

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
        match method.room(buffers.work.len(), self.order.word) {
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
            long(self.decrypt(Decrypt::Kind), 1),
            self.address(self.decrypt(Decrypt::User), self.order.user),
            self.address(self.decrypt(Decrypt::Reserve), u64::from(at)),
            word(self.decrypt(Decrypt::Length), reserve),
            word(self.decrypt(Decrypt::Number), self.entry.folder),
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
}
