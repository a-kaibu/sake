//! `IOU_PBUF_RING_MMAP` の輪の置き場所。Linux 6.8 は一度取った置き場所を輪の終わりまで持ち、
//! 次の登録で空いたものの中から一番小さく収まるものを使う (`io_lookup_buf_free_entry`)。中身は残る。

use super::Part;
use crate::errno::Errno;

/// ページのバイト数。
const PAGE: u64 = 4096;

/// 置き場所一つ。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Slot {
    /// 取ったときの輪のバイト数。
    bytes: u32,
    /// 使っている組。
    group: Option<u16>,
}

/// 置き場所の番号と大きさ。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Place {
    /// 置き場所の番号。
    pub slot: u32,
    /// 取ったときの輪のバイト数。
    pub bytes: u32,
}

impl Place {
    /// 分け合うメモリの中の番号。輪の二つの部分の後ろ。
    ///
    /// # 契約
    /// - 後: 置き場所ごと、輪の部分ごとに違う @test(sake-linux-core uring::tests::rings::pool_slots_are_reused_best_fit)
    #[must_use]
    pub const fn part(self) -> u32 {
        Part::Entries.index().saturating_add(1).saturating_add(self.slot)
    }

    /// `mmap` できる長さ。輪の収まる 2 の冪の数のページ。
    ///
    /// # 契約
    /// - 後: ページの 2 の冪倍で、輪のバイト数以上 @test(sake-linux-core uring::tests::rings::pool_slots_are_reused_best_fit)
    #[must_use]
    pub fn mappable(self) -> u64 {
        u64::from(self.bytes).div_ceil(PAGE).max(1).next_power_of_two().saturating_mul(PAGE)
    }
}

/// 一つの輪の置き場所の全て。
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Pool {
    slots: Vec<Slot>,
}

impl Pool {
    /// 組 `asked` の輪の置き場所を取る。空いた中で一番小さく収まるもの、無ければ新しいもの。
    ///
    /// # 契約
    /// - 後: 使っていない、大きさの足りる置き場所 @test(sake-linux-core uring::tests::rings::pool_slots_are_reused_best_fit)
    pub fn take(&mut self, asked: Wish) -> Place {
        let mut best: Option<(Place, &mut Slot)> = None;
        let mut count = 0_u32;
        for (slot, held) in (0_u32..).zip(&mut self.slots) {
            count = slot.wrapping_add(1);
            if held.group.is_none() && held.bytes >= asked.bytes && best.as_ref().is_none_or(|(found, _)| held.bytes < found.bytes) {
                best = Some((Place { slot, bytes: held.bytes }, held));
            }
        }
        if let Some((place, held)) = best {
            held.group = Some(asked.group);
            return place;
        }
        // (置き場所は組の数より多くならないので `count` は桁あふれしない)
        self.slots.push(Slot { bytes: asked.bytes, group: Some(asked.group) });
        Place { slot: count, bytes: asked.bytes }
    }

    /// 組 `group` の置き場所。
    #[must_use]
    pub fn find(&self, group: u16) -> Option<Place> {
        (0_u32..).zip(&self.slots).find(|(_, held)| held.group == Some(group)).map(|(slot, held)| Place { slot, bytes: held.bytes })
    }

    /// 組 `group` の輪を `span` バイト `mmap` するときの置き場所。
    ///
    /// # 契約
    /// - 拒む: その組に置き場所が無いか、置き場所の収まるページより長ければ EINVAL
    /// - 後: 組の置き場所 @test(sake-linux-core uring::tests::rings::pool_slots_are_reused_best_fit)
    ///
    /// # Errors
    ///
    /// 上の条件。
    pub fn mapped(&self, Mapped { group, span }: Mapped) -> Result<Place, Errno> {
        self.find(group).filter(|place| span <= place.mappable()).ok_or(Errno::Invalid)
    }

    /// 組 `group` の置き場所を空ける。中身と大きさは残る。
    pub fn release(&mut self, group: u16) {
        for slot in &mut self.slots {
            if slot.group == Some(group) {
                slot.group = None;
            }
        }
    }

    /// 取った置き場所の、分け合うメモリの中の番号の全て。
    pub fn parts(&self) -> impl Iterator<Item = u32> + '_ {
        (0_u32..).zip(&self.slots).map(|(slot, held)| Place { slot, bytes: held.bytes }.part())
    }
}

/// 置き場所を取る頼み。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Wish {
    /// 組。
    pub group: u16,
    /// 輪のバイト数。
    pub bytes: u32,
}

/// バッファの輪を `mmap` する頼み。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Mapped {
    /// 組。
    pub group: u16,
    /// ページの境まで広げた長さ。
    pub span: u64,
}
