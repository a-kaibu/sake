//! ホストへ渡す書き込みの内容。

use sake_num::{Absent, OrAbsent as _};
use sake_save::Save;

/// [`Payload::filled`] が置き場を一度の確保で作る長さの上限。
const ONE_ALLOCATION: usize = 1 << 12;

/// 書き込みの内容: 要求を出した時点のゲストのメモリの写し (一つの不変のバッファ) と、まだ書いていない
/// 部分の始まり。
///
/// 非同期の書き込みの間にゲストは元のメモリを変え・解放しうるので、要求の時点の内容を持つ。短い転送の
/// 続き ([`Transfer::after`]) と、ホストへ渡す写し (clone) はバッファを共有し、始まりだけを進める:
/// N バイトを c バイトずつ終えるホストでも、写すのは最初の N バイトだけ (続きごとに残りを写すと
/// O(N²/c)。レビュー ada52fb7 §2)。
#[derive(Clone, Debug, Save)]
#[save(valid = |payload: &Payload| payload.start <= payload.whole.len())]
pub struct Payload {
    whole: std::rc::Rc<[u8]>,
    start: usize,
}

impl Payload {
    /// `bytes` の全体。
    ///
    /// # 契約
    /// - 後: `bytes` の全体を内容とする (写しは作らない) @test(a_continuation_starts_where_the_moved_bytes_end)
    #[must_use]
    pub fn new(bytes: Vec<u8>) -> Payload {
        Payload { whole: bytes.into(), start: 0 }
    }

    /// `len` バイトの内容を `fill` で埋めて作る。[`ONE_ALLOCATION`] バイトまでは内容の置き場を一度だけ確保する
    /// ([`Payload::new`] は `Vec` から写すので二度になる)。それより大きいと、置き場を 0 で埋める費用が長さに比例して
    /// かかるので (`Rc` は 0 の頁を確保できない)、`Vec` で受けて写す。
    ///
    /// # 契約
    /// - 拒む: `fill` が断れば、その値
    /// - 後: 0 で始めた `len` バイトを `fill` が書いたものを内容とする @test(a_filled_payload_holds_what_was_written)
    pub fn filled<E>(len: usize, fill: impl FnOnce(&mut [u8]) -> Result<(), E>) -> Result<Payload, E> {
        if len > ONE_ALLOCATION {
            let mut bytes = vec![0; len];
            fill(&mut bytes)?;
            return Ok(Payload::new(bytes));
        }
        let mut whole: std::rc::Rc<[u8]> = std::iter::repeat_n(0, len).collect();
        fill(std::rc::Rc::make_mut(&mut whole))?;
        Ok(Payload { whole, start: 0 })
    }

    /// まだ書いていない内容。
    ///
    /// # 契約
    /// - 後: 始まりから終わりまでの内容 @test(a_continuation_starts_where_the_moved_bytes_end)
    #[must_use]
    pub fn bytes(&self) -> &[u8] {
        self.whole.get(self.start..).absent(Absent::PastEnd, &[])
    }

    /// 先頭の `done` バイトの後 (バッファを共有する)。
    ///
    /// # 契約
    /// - 拒む: `done` が長さを超えれば `None` @test(a_continuation_starts_where_the_moved_bytes_end)
    /// - 後: 始まりを `done` 進めた内容。バッファは写さない @test(a_partly_completed_write_copies_its_data_once)
    pub(super) fn skip(&self, done: usize) -> Option<Payload> {
        let start = self.start.checked_add(done).filter(|start| *start <= self.whole.len())?;
        Some(Payload { whole: std::rc::Rc::clone(&self.whole), start })
    }
}
