//! バッファの輪 (`IORING_REGISTER_PBUF_RING`)。輪はゲストのメモリ (登録の間ページを固定する) か、
//! カーネルが取ってプログラムに `mmap` で見せるメモリ (`IOU_PBUF_RING_MMAP`) で、選ぶときに読む。

use core::ops::Range;

use sake_core::host::{Clock, Console, Control};
use sake_files::store::Store;
use sake_guestmem::region::Region;
use sake_linux_core::uring::{Backing, ELEMENT_BYTES, Offered, RingAsking, Wish, admits_ring, asked_group, asked_status};
use sake_process::abort::Abort;
use sake_process::space::{Object, PAGE_BYTES, page_up};

use crate::calls::{Failure, Service};
use crate::end::{Case, state};
use crate::errno::Errno;
use crate::input::Input;

/// 固定したページを読む間だけ置く番地の下限。
const LOWEST: u64 = 0x1_0000;
/// 末尾の欄の、輪の先頭からの位置。
const TAIL: u64 = 14;
/// `IORING_REGISTER_PBUF_RING`。
pub(super) const REGISTER: u32 = 22;
/// `IORING_UNREGISTER_PBUF_RING`。
pub(super) const UNREGISTER: u32 = 23;
/// `IORING_REGISTER_PBUF_STATUS`。
pub(super) const STATUS: u32 = 26;

impl<R: Region, H: Clock + Console + Control, I: Input, S: Store> Service<'_, R, H, I, S> {
    /// バッファの輪の登録・解除・様子。
    ///
    /// # 契約
    /// - 拒む: `count` が 1 でないか `argument` が 0 なら EINVAL、読めなければ EFAULT。他は Linux の順の誤り
    /// - 後: 登録した、解いた、または次に選ぶ要素の番号を書いた @test(uring::rings_choose_provided_buffers_like_linux)
    pub(super) fn ring_buffer_ring(&mut self, number: u64, operation: u32, argument: u64, count: u32) -> Result<u64, Failure> {
        if argument == 0 || count != 1 {
            return Err(Errno::Invalid.into());
        }
        let Some(bytes) = self.read_all(argument, 40)?.first_chunk::<40>().copied() else { return Err(state("読んだ長さが違う").into()) };
        match operation {
            REGISTER => self.register_ring(number, &bytes)?,
            UNREGISTER => {
                let group = asked_group(&bytes)?;
                let instance = self.rings.get_mut(number).ok_or(state("輪が無い"))?;
                instance.groups.unmap(group)?;
                match instance.mapped.remove(&group) {
                    Some(pinned) => self.memory.space.unpin(pinned)?,
                    // (カーネルが取った置き場所は、空けて次の登録に使う)
                    None => instance.pool.release(group),
                }
            }
            _ => {
                let group = asked_status(&bytes)?;
                let head = self.rings.get(number).ok_or(state("輪が無い"))?.groups.head(group)?;
                self.write_all(argument.saturating_add(4), &u32::from(head).to_le_bytes())?;
            }
        }
        Ok(0)
    }

    /// `IORING_REGISTER_PBUF_RING`。
    fn register_ring(&mut self, number: u64, bytes: &[u8; 40]) -> Result<(), Failure> {
        let asking = admits_ring(bytes)?;
        let RingAsking { backing, entries, group } = asking;
        self.rings.get_mut(number).ok_or(state("輪が無い"))?.groups.registrable(group)?;
        let size = u32::from(entries).saturating_mul(ELEMENT_BYTES);
        match backing {
            Backing::Given(address) => self.pin_ring(number, group, address..address.checked_add(page_up(size.into())).ok_or(Errno::BadAddress)?)?,
            Backing::Kernel => {
                let place = self.rings.get_mut(number).ok_or(state("輪が無い"))?.pool.take(Wish { group, bytes: size });
                self.memory.space.open_sparse(Object::Queue { number, part: place.part() }, place.mappable());
            }
        }
        self.rings.get_mut(number).ok_or(state("輪が無い"))?.groups.map(asking);
        Ok(())
    }

    /// プログラムが渡した輪のページを、登録の間固定する。
    fn pin_ring(&mut self, number: u64, group: u16, pages: Range<u64>) -> Result<(), Failure> {
        self.writable(&pages)?;
        if self.memory.maps_files(&pages) {
            return Err(Failure::Unsupported(Case::FileMapping));
        }
        debug_assert!(pages.start.is_multiple_of(PAGE_BYTES));
        let pinned = self.memory.space.pin(&pages)?;
        self.rings.get_mut(number).ok_or(state("輪が無い"))?.mapped.insert(group, pinned);
        Ok(())
    }

    /// 組 `group` から次に使うバッファ。並びの組なら取り出し、輪の組なら先頭を読む。無ければ `None`。
    pub(super) fn ring_offered(&mut self, number: u64, group: u16) -> Result<Option<Offered>, Failure> {
        let instance = self.rings.get_mut(number).ok_or(state("輪が無い"))?;
        let Some(mapping) = instance.groups.mapping(group) else { return Ok(instance.groups.take(group)) };
        let Some(pinned) = instance.mapped.get(&group) else {
            let place = instance.pool.find(group).ok_or(state("輪の置き場所が無い"))?;
            return self.pooled_element(Object::Queue { number, part: place.part() }, mapping);
        };
        let within = LOWEST..self.abi.task_end();
        let shown = self.memory.space.show_pinned(pinned, &within)?.ok_or(Errno::NoMemory)?;
        let element = self.ring_element(shown.start, mapping);
        self.memory.space.unmap(&shown)?.map_err(|resource| Failure::from(Abort::Limit(resource)))?;
        element
    }

    /// カーネルが取った置き場所の輪の、次の要素。
    fn pooled_element(&self, object: Object, mapping: sake_linux_core::uring::Mapping) -> Result<Option<Offered>, Failure> {
        let mut tail = [0; 2];
        self.memory.space.read_sparse(object, TAIL, &mut tail)?;
        let Some(place) = mapping.next(u16::from_le_bytes(tail)) else { return Ok(None) };
        let mut element = [0; 16];
        self.memory.space.read_sparse(object, place.into(), &mut element)?;
        Ok(Some(Offered::read(&element)))
    }

    /// `at` に置いた輪の、次の要素。
    fn ring_element(&mut self, at: u64, mapping: sake_linux_core::uring::Mapping) -> Result<Option<Offered>, Failure> {
        let Some(tail) = self.read_all(at.saturating_add(TAIL), 2)?.first_chunk::<2>().copied() else { return Err(state("読んだ長さが違う").into()) };
        let Some(place) = mapping.next(u16::from_le_bytes(tail)) else { return Ok(None) };
        let Some(element) = self.read_all(at.saturating_add(place.into()), 16)?.first_chunk::<16>().copied() else { return Err(state("読んだ長さが違う").into()) };
        Ok(Some(Offered::read(&element)))
    }
}
