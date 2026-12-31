//! ゲストの 0 で終わる文字列 (バイトの並びと UTF-16 の単位の並び) を読む。

use super::Memory;
use crate::guest::{PAGE, Va, host_len};
use sake_cpu::exec::MemFault;
use sake_num::Clamped;

impl Memory<'_> {
    /// 速い経路の表にある一頁の、`at` から読める単位だけをまとめて貸す。表に入るのは頁全体の読みを許す対応だけ。
    /// 直接借りられない領域 (wasmi の Store) からは、一時領域に入る分を写す。
    fn window<'a, const WIDTH: usize>(&'a self, at: Va, left: usize, buffer: &'a mut [[u8; WIDTH]]) -> Option<&'a [[u8; WIDTH]]> {
        let room = host_len(PAGE.saturating_sub(at.get() % PAGE));
        let count = left.min(room.checked_div(WIDTH)?);
        if count == 0 {
            return None;
        }
        let position = self.backings.tlbs.narrow.get(&self.process)?.lookup(at.kome(), kome::Access::Read)?;
        let len = count.checked_mul(WIDTH)?;
        if let Some(bytes) = self.region.view(position, len).filter(|bytes| bytes.len() == len) {
            return Some(bytes.as_chunks::<WIDTH>().0);
        }
        let batch = count.min(buffer.len());
        let units = buffer.get_mut(..batch)?;
        self.region.read(position, units.as_flattened_mut()).then_some(units)
    }

    /// 終端までを頁ごとに探す。表の外や、UTF-16 の一単位が二頁にまたがる所は、通常の読みで一単位だけ確かめる。
    /// これで終端の先の頁には触れず、失敗した時は最初に読めない番地が残る。
    fn terminated<const WIDTH: usize, B: Default>(&mut self, mut at: Va, limit: usize, append: impl Fn(&mut B, &[[u8; WIDTH]])) -> Result<Option<B>, MemFault> {
        let mut text = B::default();
        let mut taken = 0_usize;
        let mut buffer = [[0; WIDTH]; 64];
        while taken < limit {
            let mut first = [0; WIDTH];
            let units = if let Some(units) = self.window(at, limit.saturating_sub(taken), &mut buffer) {
                units
            } else {
                self.read(at, &mut first)?;
                core::slice::from_ref(&first)
            };
            if let Some(prefix) = units.split(|unit| *unit == [0; WIDTH]).next() {
                append(&mut text, prefix);
                taken = taken.saturating_add(prefix.len());
                if prefix.len() < units.len() {
                    return Ok(Some(text));
                }
            }
            at = at.wrapping_add(u32::clamped(units.as_flattened().len()));
        }
        Ok(None)
    }

    /// 0 で終わる UTF-16 の単位の並び (リトルエンディアン) を、終わりの 0 を含めずに読む。`limit` 単位読んでも
    /// 終わらなければ `None`。
    ///
    /// # 契約
    /// - 拒む: 終わりの 0 か `limit` 単位までのどこかが読めなければ fault @test(accesses_are_whole_or_change_nothing)
    /// - 後: 終わりの 0 を含めない単位の並び。`limit` 単位読んでも 0 が無ければ `None` @test(accesses_are_whole_or_change_nothing)
    /// - 失敗: 変えうる self.broken, self.fault — 理由か障害を覚える @test(accesses_are_whole_or_change_nothing)
    /// - 順序: 終端か上限まで前から探し、次の頁を先に読まない @test(the_guard_is_reached_only_if_the_next_unit_needs_it)
    #[flux_rs::spec(fn(&mut Self, Va, usize) -> Result<Option<Vec<u16>>, MemFault>)]
    pub fn read_wide_string(&mut self, addr: Va, limit: usize) -> Result<Option<Vec<u16>>, MemFault> {
        self.terminated(addr, limit, |text: &mut Vec<u16>, units| text.extend(units.iter().copied().map(u16::from_le_bytes)))
    }

    /// 0 で終わるバイト列を、終わりの 0 を含めずに読む。`limit` バイト読んでも終わらなければ `None`。
    ///
    /// # 契約
    /// - 拒む: 終わりの 0 か `limit` バイトまでのどこかが読めなければ fault @test(accesses_are_whole_or_change_nothing)
    /// - 後: 終わりの 0 を含めないバイト列。`limit` バイト読んでも 0 が無ければ `None` @test(accesses_are_whole_or_change_nothing)
    /// - 失敗: 変えうる self.broken, self.fault — 理由か障害を覚える @test(accesses_are_whole_or_change_nothing)
    /// - 順序: 終端か上限まで前から探し、次の頁を先に読まない @test(the_guard_is_reached_only_if_the_next_unit_needs_it)
    #[flux_rs::spec(fn(&mut Self, Va, usize) -> Result<Option<Vec<u8>>, MemFault>)]
    pub fn read_c_string(&mut self, addr: Va, limit: usize) -> Result<Option<Vec<u8>>, MemFault> {
        self.terminated::<1, _>(addr, limit, |text: &mut Vec<u8>, units| text.extend_from_slice(units.as_flattened()))
    }

    /// [`Memory::read_c_string`] を呼ぶ側の置き場へ読む (短い名前なら確保しない置き場を渡せる)。
    ///
    /// # 契約
    /// - 拒む: `read_c_string` と同じ
    /// - 後: `read_c_string` と同じバイト列 @test(accesses_are_whole_or_change_nothing)
    /// - 失敗: 変えうる self.broken, self.fault — 理由か障害を覚える @test(accesses_are_whole_or_change_nothing)
    pub fn read_c_string_into<B: Default + Extend<u8>>(&mut self, addr: Va, limit: usize) -> Result<Option<B>, MemFault> {
        self.terminated::<1, _>(addr, limit, |text: &mut B, units| text.extend(units.as_flattened().iter().copied()))
    }
}
