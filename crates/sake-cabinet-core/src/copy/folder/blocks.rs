//! ブロックを読んで伸張する。

use super::super::entries::{FROM_PREVIOUS_TO_NEXT, TO_NEXT};
use super::super::{Act, Buffers, Call, Decrypt, Fault, Job, Load, Method, Phase, Reply, Room, long, word};
use crate::block::{self, Unpacker};
use super::{OUTPUT};

impl Job {
    /// 次のブロックの見出しを読む。まとまりのブロックの数は確かめず、続くバイトを次のブロックとして読む。
    pub(super) fn next_block(&mut self, buffers: &Buffers) -> Act {
        let file = self.contents();
        let size = 8_u32.saturating_add(u32::from(self.cabinet.data_reserve));
        self.read(Phase::BlockHeader, file, buffers.data_at, size)
    }

    /// ブロックの見出しを読んだ。中身を入力の置き場へ読む。
    pub(in crate::copy) fn block_header(&mut self, buffers: &Buffers, reply: Reply<'_>) -> Act {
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
        if buffers.method.is_none_or(|method| !matches!(method.room(0, self.order.word), Room::Alloc(room) if whole <= room)) {
            return self.fail(Fault::Corrupt);
        }
        let file = self.contents();
        let at = input.wrapping_add(self.held);
        let loads = vec![Load { at: input, len: whole }, Load { at: output, len: OUTPUT }];
        self.call(Phase::BlockData, Vec::new(), Call::Read { file, at, len: packed }, loads)
    }

    /// 中身を読んだ。検査の数を確かめ、復号してから展開する。
    pub(in crate::copy) fn block_data(&mut self, buffers: &Buffers, reply: Reply<'_>) -> Act {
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
    pub(super) fn unlock_block(&mut self, buffers: &Buffers, packed: u32) -> Act {
        let reserve = u16::from(self.cabinet.data_reserve);
        let at = if reserve == 0 { 0 } else { buffers.data_at.wrapping_add(8) };
        let (Some(&input), Some(&output), Ok(count)) = (buffers.work.first(), buffers.work.get(1), u16::try_from(packed)) else {
            return self.fail(Fault::Corrupt);
        };
        let split = block::unpacked(&self.block) == Some(0);
        let whole = self.held.saturating_add(packed);
        let stores = vec![
            long(self.decrypt(Decrypt::Kind), 2),
            self.address(self.decrypt(Decrypt::User), self.order.user),
            self.address(self.decrypt(Decrypt::Reserve), u64::from(at)),
            word(self.decrypt(Decrypt::Length), reserve),
            self.address(self.decrypt(Decrypt::Data), u64::from(input.wrapping_add(self.held))),
            word(self.decrypt(Decrypt::Count), count),
            long(self.decrypt(Decrypt::Split), u32::from(split)),
            word(self.decrypt(Decrypt::Partial), 0),
        ];
        let loads = vec![Load { at: input, len: whole }, Load { at: output, len: OUTPUT }];
        self.call(Phase::BlockUnlocked, stores, Call::Decrypt, loads)
    }

    /// 復号の関数がブロックを直した。
    pub(in crate::copy) fn block_unlocked(&mut self, buffers: &Buffers, reply: Reply<'_>) -> Act {
        if reply.value == u32::MAX {
            return self.fail(Fault::Abort);
        }
        let Some(packed) = block::packed(&self.block) else {
            return self.fail(Fault::Corrupt);
        };
        self.whole(buffers, reply.part(0), reply.part(1), packed)
    }

    /// 読んだ部分を含むブロックを、切れていれば次の書庫の続きと合わせ、揃っていれば展開する。
    pub(super) fn whole(&mut self, buffers: &Buffers, data: &[u8], window: &[u8], packed: u32) -> Act {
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
    pub(super) fn expand(&mut self, buffers: &Buffers, data: &[u8], window: &[u8]) -> Act {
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
                stores.insert(0, crate::copy::Store { at: output, bytes: plain });
                Act::Call { stores, call, loads }
            }
            end @ (Act::Done { .. } | Act::Refused(_)) => end,
        }
    }
}
