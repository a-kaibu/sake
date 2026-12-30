//! 試験で組むファイルの部品: コマンドと、鎖の欄。

use super::{DATA, short};

pub(crate) fn put(out: &mut [u8], at: usize, bytes: &[u8]) {
    out.get_mut(at..at.saturating_add(bytes.len())).unwrap().copy_from_slice(bytes);
}

pub(crate) fn command(id: u32, body: &[u8]) -> Vec<u8> {
    let mut out = id.to_le_bytes().to_vec();
    out.extend_from_slice(&u32::try_from(body.len().saturating_add(8)).unwrap().to_le_bytes());
    out.extend_from_slice(body);
    out
}

pub(crate) fn segment(address: u64, offset: u64, bytes: u64) -> Vec<u8> {
    let mut body = vec![0; 64];
    put(&mut body, 16, &address.to_le_bytes());
    put(&mut body, 24, &bytes.to_le_bytes());
    put(&mut body, 32, &offset.to_le_bytes());
    put(&mut body, 40, &bytes.to_le_bytes());
    command(0x19, &body)
}

/// 鎖の欄の中身。鎖は三つのセグメントのうち二つ目 ([`DATA`] から) だけにある。
pub(crate) struct Chained<'a> {
    /// 取り込みの形の番号。
    pub(crate) format: u32,
    /// 取り込みの数。
    pub(crate) count: usize,
    pub(crate) entries: &'a [u8],
    pub(crate) names: &'a [u8],
    /// 番地の形。
    pub(crate) pointers: u16,
    /// ページごとの、最初の欄の位置。
    pub(crate) firsts: &'a [u16],
}

impl Chained<'_> {
    pub(crate) fn blob(&self) -> Vec<u8> {
        // 見出し 28 バイト、セグメントの表、データのセグメントの欄、名前の表、名前
        let starts = 28_usize;
        let fields = 16_usize;
        let size = 22_usize.saturating_add(self.firsts.len().saturating_mul(2));
        let table = starts.saturating_add(fields).saturating_add(size);
        let strings = table.saturating_add(self.entries.len());
        let mut out = vec![0; strings.saturating_add(self.names.len())];
        for (at, value) in [0, short(starts), short(table), short(strings), short(self.count), self.format, 0].into_iter().enumerate() {
            put(&mut out, at.saturating_mul(4), &value.to_le_bytes());
        }
        put(&mut out, starts, &3_u32.to_le_bytes());
        put(&mut out, starts.saturating_add(8), &short(fields).to_le_bytes());
        let at = starts.saturating_add(fields);
        put(&mut out, at, &short(size).to_le_bytes());
        put(&mut out, at.saturating_add(4), &0x1000_u16.to_le_bytes());
        put(&mut out, at.saturating_add(6), &self.pointers.to_le_bytes());
        put(&mut out, at.saturating_add(8), &u64::try_from(DATA).unwrap().to_le_bytes());
        put(&mut out, at.saturating_add(20), &u16::try_from(self.firsts.len()).unwrap().to_le_bytes());
        for (page, first) in self.firsts.iter().enumerate() {
            put(&mut out, at.saturating_add(22).saturating_add(page.saturating_mul(2)), &first.to_le_bytes());
        }
        put(&mut out, table, self.entries);
        put(&mut out, strings, self.names);
        out
    }
}
