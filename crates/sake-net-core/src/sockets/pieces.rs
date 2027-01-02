//! 送り受けの入れ物の並びと、終わりの答えの返し方。`send`・`recv` は一つの入れ物で数を返し、`WSASend`・`WSARecv` は並びを
//! 使って数と旗を書く。

use sake_save::Save;
use sake_winapi::error::WinError;
use sake_winapi::guest::{Guest, Va};
use sake_winapi::step::{Answer, Halt, refuse_fault};

use super::{done, failed};
use crate::cases::Ws2_32Case;

/// 入れ物一つ。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct Piece {
    /// 番地。
    pub at: Va,
    /// 長さ。
    pub len: u32,
}

/// 順に使う入れ物。
#[derive(Clone, Debug, PartialEq, Eq, Save)]
pub enum Pieces {
    /// 一つ。
    One(Piece),
    /// 並び。
    Many(Vec<Piece>),
}

impl Pieces {
    /// 一つの入れ物。
    #[must_use]
    pub const fn one(at: Va, len: u32) -> Self {
        Self::One(Piece { at, len })
    }

    fn list(&self) -> &[Piece] {
        match self {
            Self::One(piece) => std::slice::from_ref(piece),
            Self::Many(pieces) => pieces,
        }
    }

    /// 長さの合計 (32 ビットで表せなければ最大の値)。
    ///
    /// # 契約
    /// - 後: 各入れ物の長さの和か、その上限 @test(sake-net-core sockets::tests::pieces::bytes_are_scattered_in_order)
    #[must_use]
    pub fn total(&self) -> u32 {
        self.list().iter().fold(0, |total, piece| total.saturating_add(piece.len))
    }

    /// `moved` バイトを書くと、番地が NULL の入れ物に当たるか。
    ///
    /// # 契約
    /// - 後: 書く分の届く入れ物だけを見る @test(sake-net-core sockets::tests::pieces::bytes_are_scattered_in_order)
    #[must_use]
    pub fn reaches_null(&self, moved: usize) -> bool {
        let mut left = moved;
        for piece in self.list() {
            if left == 0 {
                break;
            }
            if piece.at.get() == 0 && piece.len != 0 {
                return true;
            }
            left = left.saturating_sub(sake_num::host_len(piece.len));
        }
        false
    }

    /// 長さがあるのに番地が NULL の入れ物があるか。
    #[must_use]
    pub fn broken(&self) -> bool {
        self.list().iter().any(|piece| piece.at.get() == 0 && piece.len != 0)
    }

    /// 並びの順につないだ中身。
    ///
    /// # Errors
    ///
    /// 読めない入れ物は扱わない。
    pub fn gather(&self, guest: &mut Guest<'_>) -> Result<Vec<u8>, Halt> {
        let mut bytes = Vec::new();
        for piece in self.list().iter().filter(|piece| piece.len != 0) {
            let len = usize::try_from(piece.len).map_err(|_| Halt::Refused(Ws2_32Case::SendTooLarge.into()))?;
            bytes.extend(refuse_fault(guest.read_vec(piece.at, len), Ws2_32Case::SocketBadPointer)?);
        }
        Ok(bytes)
    }

    /// つないだ入れ物の `offset` バイト目から `bytes` を書く。入り切らない分は書かない。
    ///
    /// # 契約
    /// - 後: 前の入れ物を満たしてから次へ書く @test(sake-net-core sockets::tests::pieces::bytes_are_scattered_in_order)
    ///
    /// # Errors
    ///
    /// 書けない入れ物は扱わない。
    pub fn scatter(&self, guest: &mut Guest<'_>, offset: u32, bytes: &[u8]) -> Result<(), Halt> {
        let mut skip = offset;
        let mut rest = bytes;
        for piece in self.list() {
            if rest.is_empty() {
                break;
            }
            if skip >= piece.len {
                skip = skip.wrapping_sub(piece.len);
                continue;
            }
            let room = usize::try_from(piece.len.wrapping_sub(skip)).map_err(|_| Halt::Refused(Ws2_32Case::SocketBadPointer.into()))?;
            let (part, after) = rest.split_at_checked(room.min(rest.len())).ok_or(Halt::Refused(Ws2_32Case::SocketBadPointer.into()))?;
            if piece.at.get() == 0 {
                return Err(Halt::Refused(Ws2_32Case::SocketBadPointer.into()));
            }
            refuse_fault(guest.write(Va::new(piece.at.get().wrapping_add(skip)), part), Ws2_32Case::SocketBadPointer)?;
            rest = after;
            skip = 0;
        }
        Ok(())
    }
}

/// 数えたバイト数の返し方。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub enum Report {
    /// 戻り値で返す (`send`・`recv`)。
    Returned,
    /// 置き場に書いて 0 を返す (`WSASend`・`WSARecv`)。`flags` が 0 でなければ旗を 0 にする。
    Written {
        /// 数の置き場。NULL なら送り受けた後で WSAEFAULT。
        count: Va,
        /// 旗の置き場。
        flags: Va,
    },
}

impl Report {
    /// `moved` バイトを送り受けた答え。
    ///
    /// # Errors
    ///
    /// 書けない置き場は扱わない。
    pub fn finish(self, guest: &mut Guest<'_>, moved: u32) -> Result<Answer, Halt> {
        let Self::Written { count, flags } = self else { return Ok(Answer::fail(WinError::SUCCESS, moved)) };
        if flags.get() != 0 {
            refuse_fault(guest.write(flags, &0_u32.to_le_bytes()), Ws2_32Case::SocketBadPointer)?;
        }
        if count.get() == 0 {
            return Ok(failed(WinError::WSA_FAULT));
        }
        refuse_fault(guest.write(count, &moved.to_le_bytes()), Ws2_32Case::SocketBadPointer)?;
        Ok(done())
    }

    /// 伝文が入り切らず、`moved` バイトを残して捨てた答え。数と旗は書いてから WSAEMSGSIZE を返す。
    ///
    /// # 契約
    /// - 後: 数の置き場が無ければ WSAEFAULT が先 @test(sake-net-core sockets::tests::pieces::a_report_writes_the_count_and_clears_the_flags)
    ///
    /// # Errors
    ///
    /// 書けない置き場は扱わない。
    pub fn truncated(self, guest: &mut Guest<'_>, moved: u32) -> Result<Answer, Halt> {
        let answer = self.finish(guest, moved)?;
        Ok(match self {
            Self::Written { .. } if answer.error != done().error => answer,
            Self::Written { .. } | Self::Returned => failed(WinError::WSA_MESSAGE_SIZE),
        })
    }
}
