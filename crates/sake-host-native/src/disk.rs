//! 実ホストで開いたファイル。位置を指定した読み書きだけを持ち、`std::fs::File` の位置の移しは外へ出さない。
//!
//! Windows のホストは、2^63 - 1 の位置からの `read_to_end` を、ファイルの終わりとせずに失敗にする (docs/measured/kernel32.md)。
//! ゲストは 2^63 - 1 まで位置を移して読め、0 バイト読めて成功する (guest/fileinfo.golden の move.huge)。長さを確かめずに
//! 読む道が無いように、開いたファイルは [`Disk`] としてだけ持つ。

use std::fs::File;
use std::io::{self, Read, Seek, SeekFrom, Write};

use sake::guest::host_len;

/// 開いたファイル。
#[derive(Debug)]
pub(crate) struct Disk(File);

impl Disk {
    /// 開いたファイル `file`。
    ///
    /// # 契約
    /// - 後: `file` を読み書きする [`Disk`] @test(reading_past_the_end_is_empty_at_any_offset)
    pub(crate) const fn new(file: File) -> Disk {
        Disk(file)
    }

    /// `offset` から最大 `len` バイト読む。終わり以後からは、ホストへ読みを頼まずに空の内容。
    ///
    /// # 契約
    /// - 拒む: 長さを調べられない、位置を移せない、または読めなければその失敗
    /// - 後: 終わりより前なら `offset` から終わりか `len` バイトまでの内容、終わり以後なら空 @test(reading_past_the_end_is_empty_at_any_offset)
    /// - 変える: self
    /// - 失敗: 変えうる self — 位置を移した後で止まる
    ///
    /// 篩型で絞らない: 位置と長さはどの値でも (終わり以後は空)
    #[flux_rs::spec(fn(&mut Self, u64, u32) -> io::Result<Vec<u8>>)]
    pub(crate) fn read(&mut self, offset: u64, len: u32) -> io::Result<Vec<u8>> {
        let mut data = Vec::new();
        if offset < self.0.metadata()?.len() {
            self.0.seek(SeekFrom::Start(offset))?;
            (&mut self.0).take(u64::from(len)).read_to_end(&mut data)?;
            data.truncate(host_len(len));
        }
        Ok(data)
    }

    /// `offset` へ `data` を全て書く。
    ///
    /// # 契約
    /// - 拒む: 位置を移せないか、書けなければその失敗
    /// - 後: `offset` から `data` の全てが入る @test(the_written_bytes_are_read_back)
    /// - 変える: self
    /// - 失敗: 変えうる self — 位置を移した後か、書く途中で止まる
    ///
    /// 篩型で絞らない: 位置と切れ端の長さはどの値でも (ホストへ渡すだけ)
    #[flux_rs::spec(fn(&mut Self, u64, &[u8]) -> io::Result<()>)]
    pub(crate) fn write(&mut self, offset: u64, data: &[u8]) -> io::Result<()> {
        self.0.seek(SeekFrom::Start(offset))?;
        self.0.write_all(data)
    }

    /// 長さを `len` にする。
    ///
    /// # 契約
    /// - 拒む: ホストが長さを変えられなければその失敗
    /// - 後: 長さは `len` で、伸びた分は 0 @test(the_written_bytes_are_read_back)
    /// - 失敗: 何も変えない
    ///
    /// 篩型で絞らない: 長さはどの値でも (ホストへ渡すだけ)
    #[flux_rs::spec(fn(&Self, u64) -> io::Result<()>)]
    pub(crate) fn resize(&self, len: u64) -> io::Result<()> {
        self.0.set_len(len)
    }
}

#[cfg(test)]
mod tests {
    use super::Disk;
    use sake_harness::Scratch;

    /// 終わりまでと終わり以後の読み。表せる最も大きい位置でも、ホストの失敗でなく空の内容になる。
    #[test]
    fn reading_past_the_end_is_empty_at_any_offset() {
        let dir = Scratch::new("past-end").unwrap();
        std::fs::write(dir.join("four"), b"abcd").unwrap();
        let mut disk = Disk::new(std::fs::File::open(dir.join("four")).unwrap());
        assert_eq!(disk.read(1, 2).unwrap(), b"bc");
        assert_eq!(disk.read(3, 32).unwrap(), b"d");
        for offset in [4, 5, 1 << 32, i64::MAX.unsigned_abs() - 1, i64::MAX.unsigned_abs(), u64::MAX] {
            assert_eq!(disk.read(offset, 32).unwrap(), b"", "{offset}");
        }
    }

    /// 離れた所へ書いて伸ばし、縮めて伸ばした後の内容。
    #[test]
    fn the_written_bytes_are_read_back() {
        let dir = Scratch::new("written").unwrap();
        let file = std::fs::OpenOptions::new().read(true).write(true).create_new(true).open(dir.join("new")).unwrap();
        let mut disk = Disk::new(file);
        disk.write(3, b"xyz").unwrap();
        disk.write(1, b"b").unwrap();
        assert_eq!(disk.read(0, 32).unwrap(), b"\0b\0xyz");
        disk.resize(4).unwrap();
        disk.resize(6).unwrap();
        assert_eq!(disk.read(0, 32).unwrap(), b"\0b\0x\0\0");
    }
}
