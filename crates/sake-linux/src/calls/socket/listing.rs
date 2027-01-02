//! `msghdr` を読む。

use super::*;
use crate::end::state;
use sake_linux_core::errno::Errno;
use sake_linux_core::uring::Rooms;
use sake_cpu::alu::low32;
use super::{Header, HEADER_FIELDS, MOST_PIECES};

/// 組から選ぶ recvmsg が、受け付けで `msghdr` から読むもの。
pub(in crate::calls) struct Listed {
    /// 並びの長さの欄。
    pub(in crate::calls) length: u64,
    /// 名前と補助の内容の場所の長さ。
    pub(in crate::calls) rooms: Rooms,
}

/// `msghdr` の欄。
struct Listing {
    name: u64,
    name_length: u32,
    /// `msg_namelen` の欄そのもの。
    given_name_length: u32,
    table: u64,
    count: u64,
    control: u64,
    control_length: u64,
}

impl<R: Region, H: Clock + Console + Control, I: Input, S: Store> Service<'_, R, H, I, S> {
    /// `msghdr` を読む。
    ///
    /// # 契約
    /// - 拒む: 読めなければ EFAULT、名前の長さが負なら EINVAL、並びが 1024 を超えれば EMSGSIZE、
    /// - 後: 欄の値 @test(processes_behave_like_linux)
    /// - 失敗: 変えうる self.memory — スタックを伸ばした後で断る
    #[flux_rs::spec(fn(&mut Self, i32, Address) -> Result<Header, Failure>)]
    pub(super) fn header(&mut self, fd: i32, at: Address) -> Result<Header, Failure> {
        let Listing { name, name_length, table, count, control, control_length, .. } = self.listing(at)?;
        if count > MOST_PIECES {
            return Err(Errno::MessageTooLong.into());
        }
        let descriptor = u32::try_from(fd).map_err(|_| state("記述子"))?;
        let pieces = self.pieces(descriptor, table, count)?;
        Ok(Header { name, name_length, pieces, control, control_length })
    }

    /// `at` の `msghdr` を、並びの代わりに `piece` へ受ける形で読む。並びは一つまでで、中の番地は読まない。
    pub(super) fn chosen_header(&mut self, at: Address, piece: Piece) -> Result<Header, Failure> {
        let Listing { name, name_length, control, control_length, .. } = self.listing(at)?;
        Ok(Header { name, name_length, pieces: vec![piece], control, control_length })
    }

    /// `at` の `msghdr` の欄。
    fn listing(&mut self, at: Address) -> Result<Listing, Failure> {
        let mut bytes = vec![0; self.abi.word().saturating_mul(HEADER_FIELDS)];
        if self.memory.copy_in(at, &mut bytes)? < bytes.len() {
            return Err(Errno::BadAddress.into());
        }
        let words = self.abi.decode(&bytes);
        let &[name, name_length, table, count, control, control_length, _] = words.as_slice() else { return Err(state("msghdr の欄").into()) };
        let given_name_length = low32(name_length);
        let name_length = if name == 0 { 0 } else { given_name_length.cast_signed() };
        let Ok(name_length) = u32::try_from(name_length) else { return Err(Errno::Invalid.into()) };
        Ok(Listing { name, name_length, given_name_length, table, count, control, control_length })
    }

    /// 並びが一つまでの `msghdr` の、並びの長さの欄と、名前と補助の内容の場所の長さ。並びが無ければ長さは 0。二つ以上は EINVAL。
    pub(in crate::calls) fn message_listed(&mut self, at: Address) -> Result<Listed, Failure> {
        let Listing { given_name_length, table, count, control_length, .. } = self.listing(at)?;
        let length = match count {
            0 => 0,
            1 => {
                let bytes = self.read_all(table, self.abi.word().saturating_mul(2))?;
                self.abi.decode(&bytes).get(1).copied().ok_or(state("読んだ長さが違う"))?
            }
            _ => return Err(Errno::Invalid.into()),
        };
        Ok(Listed { length, rooms: Rooms { name: given_name_length, control: control_length } })
    }
}
