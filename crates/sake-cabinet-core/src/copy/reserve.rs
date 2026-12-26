//! 予備の場所と、まとまりとブロックの見出しの置き場。
//!
//! 見出しの予備の場所は、大きさが前の書庫と同じなら同じ置き場を使い、違えば返して取り直す。まとまりとブロックの予備の大きさは
//! 初めの書庫で決まり、違う書庫は FDIERROR_RESERVE_MISMATCH になる。置き場を得られなかった見出しの予備は大きさだけを覚えるので、
//! 次の呼び出しは番地 0 へ読もうとする (Windows も同じで、そこで落ちる)。

use super::{Act, Buffers, Call, Fault, Job, Phase, Reply, SCRATCH};

/// 予備の場所がある旗。
const RESERVE_FLAG: u16 = 4;

impl Job {
    /// 見出しを読んだ。予備の場所の大きさを読む。
    pub(super) fn reserved(&mut self, buffers: &mut Buffers) -> Act {
        if self.cabinet.flags & RESERVE_FLAG == 0 {
            return self.reserve_room(buffers);
        }
        let (file, at) = (self.tables(), self.at(SCRATCH));
        self.read(Phase::ReserveSizes, file, at, 4)
    }

    /// 予備の場所の大きさを読んだ。
    pub(super) fn reserve_sizes(&mut self, buffers: &mut Buffers, reply: Reply<'_>) -> Act {
        let Some([h0, h1, folder, data]) = reply.array() else {
            return self.fail(Fault::Corrupt);
        };
        self.cabinet.header_reserve = u16::from_le_bytes([h0, h1]);
        self.cabinet.folder_reserve = folder;
        self.cabinet.data_reserve = data;
        self.reserve_room(buffers)
    }

    /// 見出しの予備の場所の置き場を整える。
    pub(super) fn reserve_room(&mut self, buffers: &mut Buffers) -> Act {
        let size = u32::from(self.cabinet.header_reserve);
        if size != buffers.header_size {
            if buffers.header_at != 0 {
                let at = core::mem::take(&mut buffers.header_at);
                return self.call(Phase::ReserveFreed, Vec::new(), Call::Free { at }, Vec::new());
            }
            buffers.header_size = size;
            if size != 0 {
                return self.call(Phase::ReserveAllocated, Vec::new(), Call::Alloc { size }, Vec::new());
            }
        }
        self.reserve_content(buffers)
    }

    /// 見出しの予備の場所の置き場を得た。
    pub(super) fn reserve_allocated(&mut self, buffers: &mut Buffers, reply: Reply<'_>) -> Act {
        if reply.value == 0 {
            return self.fail(Fault::Alloc);
        }
        buffers.header_at = reply.value;
        self.reserve_content(buffers)
    }

    /// 見出しの予備の場所を読む。
    fn reserve_content(&mut self, buffers: &mut Buffers) -> Act {
        let size = u32::from(self.cabinet.header_reserve);
        if size == 0 {
            return self.check_sizes(buffers);
        }
        let (file, at) = (self.tables(), buffers.header_at);
        self.call(Phase::ReserveRead, Vec::new(), Call::Read { file, at, len: size }, Vec::new())
    }

    /// 見出しの予備の場所を読んだ。
    pub(super) fn reserve_read(&mut self, buffers: &mut Buffers, reply: Reply<'_>) -> Act {
        if reply.value != u32::from(self.cabinet.header_reserve) {
            return self.fail(Fault::Corrupt);
        }
        self.check_sizes(buffers)
    }

    /// まとまりとブロックの予備の大きさを前の書庫と照らす。
    fn check_sizes(&mut self, buffers: &mut Buffers) -> Act {
        let sizes = [self.cabinet.folder_reserve, self.cabinet.data_reserve];
        if *buffers.sizes.get_or_insert(sizes) != sizes {
            return self.fail(Fault::Reserve);
        }
        if buffers.folder_at == 0 {
            let size = 8_u32.saturating_add(u32::from(self.cabinet.folder_reserve));
            return self.call(Phase::FolderRoom, Vec::new(), Call::Alloc { size }, Vec::new());
        }
        self.data_buffer(buffers)
    }

    /// まとまりの見出しの置き場を得た。
    pub(super) fn folder_room(&mut self, buffers: &mut Buffers, reply: Reply<'_>) -> Act {
        if reply.value == 0 {
            return self.fail(Fault::Alloc);
        }
        buffers.folder_at = reply.value;
        self.data_buffer(buffers)
    }

    /// ブロックの見出しの置き場を整える。
    fn data_buffer(&mut self, buffers: &mut Buffers) -> Act {
        if buffers.data_at == 0 {
            let size = 8_u32.saturating_add(u32::from(self.cabinet.data_reserve));
            return self.call(Phase::DataRoom, Vec::new(), Call::Alloc { size }, Vec::new());
        }
        self.named()
    }

    /// ブロックの見出しの置き場を得た。
    pub(super) fn data_room(&mut self, buffers: &mut Buffers, reply: Reply<'_>) -> Act {
        if reply.value == 0 {
            return self.fail(Fault::Alloc);
        }
        buffers.data_at = reply.value;
        self.named()
    }
}
