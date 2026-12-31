//! ディレクトリの名前一つの並び (getdents64・getdents・readdir)。

use crate::errno::Errno;

/// 名前一つの並びの形。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Layout {
    /// linux_dirent64: 番号・次の位置が 64 ビットで、種類は名前の前。
    Wide,
    /// i386 の linux_dirent: 番号・次の位置が 32 ビットで、種類は並びの最後のバイト。
    Narrow,
    /// 64 ビットの linux_dirent: 番号・次の位置が 64 ビットで、種類は並びの最後のバイト。
    Long,
}

/// 名前の種類 (`d_type`)。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    /// 文字の装置 (DT_CHR)。
    Device,
    /// 名前つきパイプ。
    Fifo,
    /// ディレクトリ (DT_DIR)。
    Directory,
    /// 普通のファイル (DT_REG)。
    File,
    /// シンボリックリンク (DT_LNK)。
    Link,
    /// ソケット (DT_SOCK)。
    Socket,
}

impl Kind {
    /// 欄の値。
    const fn value(self) -> u8 {
        match self {
            Kind::Device => 2,
            Kind::Fifo => 1,
            Kind::Directory => 4,
            Kind::File => 8,
            Kind::Link => 10,
            Kind::Socket => 12,
        }
    }
}

/// 並びにする名前一つ。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Entry<'a> {
    /// ファイルの番号 (`d_ino`)。
    pub number: u64,
    /// 種類。
    pub kind: Kind,
    /// ディレクトリの中の位置。
    pub place: i64,
    /// 名前 (終わりの 0 は含まない)。
    pub name: &'a [u8],
}

/// 並びの欄一つ: 場所と内容。
type Field = (usize, Vec<u8>);

/// 名前一つの並び。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Record {
    /// 並び全体の長さ。
    len: usize,
    /// カーネルが書く順の欄。書けない欄に当たれば、その後の欄は書かない。
    fields: Vec<Field>,
}

impl Record {
    /// `listed` の並び。`next` は次の名前の位置、`first` は一度の呼び出しの初めの名前か。
    ///
    /// # 契約
    /// - 拒む: 番号が狭い形の欄に収まらなければ EOVERFLOW
    /// - 後: 番号・長さ・種類・名前・次の位置の欄。初めの名前なら、次の位置の欄に、まずその名前の位置を書く。長さは、64 ビットの欄の形は 8、狭い形は 4 の倍数 @test(listing_into_little_room_matches_linux) @test(sake-linux-core dirent::tests::records_can_be_read_back)
    ///
    /// # Errors
    ///
    /// 番号が収まらなければ [`Errno::Overflow`]。
    pub fn new(listed: &Entry<'_>, next: i64, first: bool, layout: Layout) -> Result<Record, Errno> {
        let number = listed.number;
        let kind = vec![listed.kind.value()];
        let place = |place: i64| match layout {
            Layout::Wide | Layout::Long => (8, place.to_le_bytes().to_vec()),
            Layout::Narrow => (4, low(place.cast_unsigned())),
        };
        // (前の名前の「次の位置」を書く所で、前が無ければ自分の欄に当たる)
        let mut fields: Vec<Field> = first.then(|| place(listed.place)).into_iter().collect();
        let (len, at) = match layout {
            Layout::Wide => {
                let len = listed.name.len().saturating_add(20).next_multiple_of(8);
                fields.extend([(0, number.to_le_bytes().to_vec()), (16, half(len)), (18, kind)]);
                (len, 19)
            }
            Layout::Long => {
                let len = listed.name.len().saturating_add(20).next_multiple_of(8);
                fields.extend([(0, number.to_le_bytes().to_vec()), (16, half(len)), (len.saturating_sub(1), kind)]);
                (len, 18)
            }
            Layout::Narrow => {
                let len = listed.name.len().saturating_add(12).next_multiple_of(4);
                fields.extend([(0, narrow(number)?), (8, half(len)), (len.saturating_sub(1), kind)]);
                (len, 10)
            }
        };
        fields.extend(name(at, listed.name));
        fields.push(place(next));
        Ok(Record { len, fields })
    }

    /// readdir(2) の並び: 番号、その名前の位置、名前の長さ、名前。
    ///
    /// # 契約
    /// - 拒む: 番号が欄に収まらなければ EOVERFLOW
    /// - 後: 四つの欄 @test(listing_matches_linux)
    ///
    /// # Errors
    ///
    /// 番号が収まらなければ [`Errno::Overflow`]。
    pub fn single(listed: &Entry<'_>) -> Result<Record, Errno> {
        let number = narrow(listed.number)?;
        let mut fields = vec![(0, number), (4, low(listed.place.cast_unsigned())), (8, half(listed.name.len()))];
        fields.extend(name(10, listed.name));
        Ok(Record { len: listed.name.len().saturating_add(11), fields })
    }

    /// 並び全体の長さ。
    #[must_use]
    pub const fn len(&self) -> usize {
        self.len
    }

    /// 並びが空か (どの形も、番号の欄があるので空ではない)。
    #[must_use]
    pub const fn is_empty(&self) -> bool {
        self.len == 0
    }

    /// 元の内容 `old` の、書ける先頭の `room` バイトに欄を書いた内容と、全ての欄を書けたか。
    #[must_use]
    pub fn onto(&self, old: &[u8], room: usize) -> (Vec<u8>, bool) {
        let mut bytes: Vec<u8> = old.iter().copied().take(room).collect();
        for (at, field) in &self.fields {
            let Some(place) = at.checked_add(field.len()).and_then(|end| bytes.get_mut(*at..end)) else { return (bytes, false) };
            place.copy_from_slice(field);
        }
        (bytes, true)
    }
}

/// `at` からの名前の欄。終わりの 0 を先に書く。
fn name(at: usize, name: &[u8]) -> [Field; 2] {
    [(at.saturating_add(name.len()), vec![0]), (at, name.to_vec())]
}

/// 長さの、16 ビットの欄。
fn half(len: usize) -> Vec<u8> {
    len.to_le_bytes().iter().copied().take(2).collect()
}

/// 番号の、32 ビットの欄。
fn narrow(number: u64) -> Result<Vec<u8>, Errno> {
    u32::try_from(number).map(|number| number.to_le_bytes().to_vec()).map_err(|_| Errno::Overflow)
}

/// 数の下の 32 ビットの欄。
fn low(value: u64) -> Vec<u8> {
    value.to_le_bytes().iter().copied().take(4).collect()
}

#[cfg(test)]
mod tests;
