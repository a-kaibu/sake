//! 証明書の表に項目を足し、外して、ディレクトリと検査和を書き直す。

use sake_num::{Absent, OrAbsent as _};

use crate::checksum::{FIELD, image_sum};

use super::{Added, Image, Removed, Unmeasured, aligned};

impl Image<'_> {
    /// 項目のバイト `certificate` を表の終わりに足した像。長さ 0 の項目のある表には足せず、検査和だけを書き直す。
    ///
    /// # Errors
    ///
    /// ファイルより長い表、検査和を作れない像、収まらない大きさは測っていない。
    ///
    /// # 契約
    /// - 後: 表の終わり (表が無ければ 8 の倍数へ上げたファイルの終わり) に `certificate` を差し込み、長さを 8 の倍数へ上げた分だけ表とファイルを伸ばして、ディレクトリと検査和を書き直す @test(added_entries_are_listed_and_removed)
    pub fn add(&self, certificate: &[u8]) -> Result<Added, Unmeasured> {
        let end = self.end().ok_or(Unmeasured::Size)?;
        if self.size != 0 && end > self.file.len() {
            return Err(Unmeasured::AddBeyondFile);
        }
        let (index, counted) = self.counted();
        if !counted {
            return Ok(Added { file: self.resealed()?, index, done: false });
        }
        let block = aligned(certificate.len()).ok_or(Unmeasured::Size)?;
        let (start, at) = match self.size {
            0 => {
                let start = aligned(self.file.len()).ok_or(Unmeasured::Size)?;
                (start, start)
            }
            _ => (self.start, end),
        };
        let length = aligned(at.max(self.file.len()).saturating_add(block)).ok_or(Unmeasured::Size)?;
        let mut file = self.file.get(..at.min(self.file.len())).ok_or(Unmeasured::Size)?.to_vec();
        file.resize(at, 0);
        file.extend_from_slice(certificate);
        // 表の無い像では、表の位置はファイルの終わりより先になりうる。
        file.extend_from_slice(self.file.get(at..).absent(Absent::PastEnd, &[]));
        file.resize(length, 0);
        let size = self.size.checked_add(block).ok_or(Unmeasured::Size)?;
        self.sealed(&mut file, start, size)?;
        Ok(Added { file, index, done: true })
    }

    /// 今のディレクトリのまま検査和を書き直したファイル。
    fn resealed(&self) -> Result<Vec<u8>, Unmeasured> {
        let mut file = self.file.to_vec();
        self.sealed(&mut file, self.start, self.size)?;
        Ok(file)
    }

    /// 番号 `index` の項目を外した像。
    ///
    /// # Errors
    ///
    /// 検査和を作れない像。
    ///
    /// # 契約
    /// - 後: 項目の長さを 8 の倍数へ上げた分が表に収まれば、その分を詰めて表の終わりで切り、表が空になればディレクトリを 0 にする。長さ 0 の項目は `Kept`、他は `Refused` @test(added_entries_are_listed_and_removed)
    pub fn remove(&self, index: u32) -> Result<Removed, Unmeasured> {
        let Some((entry, end)) = self.entry(index).zip(self.end()) else { return self.refused() };
        let Some(after) = usize::try_from(entry.length).ok().and_then(aligned).and_then(|block| entry.at.checked_add(block)).filter(|after| *after <= end) else {
            return self.refused();
        };
        if after == entry.at {
            return Ok(Removed::Kept(self.resealed()?));
        }
        let Some(before) = self.file.get(..entry.at) else { return self.refused() };
        let Some(rest) = self.file.get(after..end) else { return self.refused() };
        let mut file = before.to_vec();
        file.extend_from_slice(rest);
        let size = file.len().saturating_sub(self.start);
        self.sealed(&mut file, self.start, size)?;
        Ok(Removed::Done(file))
    }

    /// 外せなかった答え。表が在ってファイルの終わりで切れている像だけ、検査和を書き直す。
    fn refused(&self) -> Result<Removed, Unmeasured> {
        if self.size != 0 && self.end() == Some(self.file.len()) {
            return Ok(Removed::Refused(Some(self.resealed()?)));
        }
        Ok(Removed::Refused(None))
    }

    /// 新しい像 `file` のディレクトリと検査和を書く。空の表は位置も 0。
    fn sealed(&self, file: &mut [u8], start: usize, size: usize) -> Result<(), Unmeasured> {
        let place = if size == 0 { 0 } else { start };
        put(file, self.directory, place);
        put(file, self.directory.saturating_add(4), size);
        let sum = image_sum(file, self.header).map_err(|_| Unmeasured::Checksum)?;
        let length = u32::try_from(file.len()).map_err(|_| Unmeasured::Checksum)?;
        let at = self.header.saturating_add(FIELD);
        if let Some(into) = file.get_mut(at..at.saturating_add(4)) {
            into.copy_from_slice(&sum.wrapping_add(length).to_le_bytes());
        }
        Ok(())
    }
}

/// `file` の位置 `at` に 32 ビットの値 `value` を書く。像を受けた後は、位置は必ずファイルの中にある。
fn put(file: &mut [u8], at: usize, value: usize) {
    let Ok(value) = u32::try_from(value) else { return };
    if let Some(into) = file.get_mut(at..at.saturating_add(4)) {
        into.copy_from_slice(&value.to_le_bytes());
    }
}
