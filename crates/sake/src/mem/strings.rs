//! ゲストの 0 で終わる文字列 (バイトの並びと UTF-16 の単位の並び) を読む。

use super::Memory;
use crate::guest::Va;
use sake_cpu::exec::MemFault;

impl Memory<'_> {
    /// 0 で終わる UTF-16 の単位の並び (リトルエンディアン) を、終わりの 0 を含めずに読む。`limit` 単位読んでも
    /// 終わらなければ `None`。
    ///
    /// # 契約
    /// - 拒む: 終わりの 0 か `limit` 単位までのどこかが読めなければ fault @test(accesses_are_whole_or_change_nothing)
    /// - 後: 終わりの 0 を含めない単位の並び。`limit` 単位読んでも 0 が無ければ `None` @test(accesses_are_whole_or_change_nothing)
    /// - 変える: self.backings, self.broken, self.fault, self.guarded, self.journal, self.region
    /// - 失敗: 変えうる self.broken, self.fault — 理由か障害を覚える @test(accesses_are_whole_or_change_nothing)
    /// - 順序: 一単位ずつ前から読む @test(accesses_are_whole_or_change_nothing)
    ///
    /// 篩型で絞らない: 上限はどの値でも (読み出すだけ — 返す長さは上限以下だが Vec の長さを Flux は結べない)
    #[flux_rs::spec(fn(&mut Self, Va, usize) -> Result<Option<Vec<u16>>, MemFault>)]
    pub fn read_wide_string(&mut self, addr: Va, limit: usize) -> Result<Option<Vec<u16>>, MemFault> {
        let mut text = Vec::new();
        let mut at = addr;
        while text.len() < limit {
            let mut pair = [0u8; 2];
            self.read(at, &mut pair)?;
            let unit = u16::from_le_bytes(pair);
            if unit == 0 {
                return Ok(Some(text));
            }
            text.push(unit);
            at = at.wrapping_add(2);
        }
        Ok(None)
    }

    /// 0 で終わるバイト列を、終わりの 0 を含めずに読む。`limit` バイト読んでも終わらなければ `None`。
    ///
    /// # 契約
    /// - 拒む: 終わりの 0 か `limit` バイトまでのどこかが読めなければ fault @test(accesses_are_whole_or_change_nothing)
    /// - 後: 終わりの 0 を含めないバイト列。`limit` バイト読んでも 0 が無ければ `None` @test(accesses_are_whole_or_change_nothing)
    /// - 変える: self.backings, self.broken, self.fault, self.guarded, self.journal, self.region
    /// - 失敗: 変えうる self.broken, self.fault — 理由か障害を覚える @test(accesses_are_whole_or_change_nothing)
    /// - 順序: 一バイトずつ前から読む @test(accesses_are_whole_or_change_nothing)
    ///
    /// 篩型で絞らない: 上限はどの値でも (読み出すだけ — 返す長さは上限以下だが Vec の長さを Flux は結べない)
    #[flux_rs::spec(fn(&mut Self, Va, usize) -> Result<Option<Vec<u8>>, MemFault>)]
    pub fn read_c_string(&mut self, addr: Va, limit: usize) -> Result<Option<Vec<u8>>, MemFault> {
        let mut text = Vec::new();
        let mut at = addr;
        while text.len() < limit {
            let mut byte = [0];
            self.read(at, &mut byte)?;
            let [byte] = byte;
            if byte == 0 {
                return Ok(Some(text));
            }
            text.push(byte);
            at = at.wrapping_add(1);
        }
        Ok(None)
    }
}
