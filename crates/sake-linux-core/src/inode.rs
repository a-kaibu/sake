//! ファイルの状態の欄の並び (stat64・stat・Arm64 の stat・statx)。

use crate::errno::Errno;

/// statx の、必ず答える欄 (STATX_BASIC_STATS)。
pub const BASIC: u32 = 0x7FF;
/// statx の、作った時刻の欄 (STATX_BTIME)。
pub const BORN: u32 = 0x800;
/// 古い stat の大きさの欄に入る最も大きい値 (MAX_NON_LFS)。
const SMALL_END: u64 = 0x7FFF_FFFF;

/// 状態の並びの形。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Layout {
    /// i386 の stat64。
    Wide,
    /// i386 の古い stat (大きさは 32 ビット)。
    Narrow,
    /// Arm64 の stat (asm-generic/stat.h)。
    Long,
    /// x86-64 の stat (リンクの数が 64 ビットで、種類と権限の前にある 144 バイト)。
    X64,
}

/// 秒と、その中のナノ秒。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Stamp {
    /// 秒。
    pub seconds: i64,
    /// 秒の中のナノ秒。
    pub nanos: u32,
}

/// 並びにする状態。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Attributes {
    /// 置き場所の番号 (`st_dev`)。
    pub device: u32,
    /// ファイルの番号 (`st_ino`)。
    pub number: u64,
    /// 種類と権限 (`st_mode`)。
    pub mode: u32,
    /// リンクの数。
    pub links: u32,
    /// 持ち主。
    pub user: u32,
    /// 持ち主の組。
    pub group: u32,
    /// 大きさ。
    pub size: u64,
    /// 一つの塊の大きさ (`st_blksize`)。
    pub block: u32,
    /// 512 バイトを一つとする、置いている所の数。
    pub blocks: u64,
    /// 読んだ時刻。
    pub accessed: Stamp,
    /// 内容を変えた時刻。
    pub modified: Stamp,
    /// 内容か状態を変えた時刻。
    pub changed: Stamp,
    /// 作った時刻。持たないもの (パイプ) もある。
    pub born: Option<Stamp>,
    /// 装置の番号 (`st_rdev`)。上の 8 ビットが大きい番号、下が小さい番号。装置でなければ 0。
    pub special: u32,
}

/// 並びに書く欄一つ: 場所と内容。
pub type Field = (u64, Vec<u8>);

impl Attributes {
    /// `layout` の並びの欄を、書く順に。欄の無い所は書かない。
    ///
    /// # 契約
    /// - 拒む: 古い形の欄に大きさかリンクの数が収まらなければ EOVERFLOW
    /// - 後: stat64 は間の空きを書かない七つの欄、他は全体の一つの欄 @test(sake-linux files_match_linux) @test(sake-linux-core inode::tests::layouts_can_be_read_back)
    ///
    /// # Errors
    ///
    /// 収まらなければ [`Errno::Overflow`]。
    pub fn fields(&self, layout: Layout) -> Result<Vec<Field>, Errno> {
        let times = [self.accessed, self.modified, self.changed];
        let halves = times.map(|time| [low(time.seconds.cast_unsigned()), time.nanos.to_le_bytes()].concat()).concat();
        Ok(match layout {
            Layout::Long => {
                let numbers = [u64::from(self.device), self.number];
                let words = [self.mode, self.links, self.user, self.group];
                sixty_four(&numbers, words, &[self.special.into(), 0, self.size, self.block.into(), self.blocks], times, 8)
            }
            Layout::X64 => {
                let numbers = [u64::from(self.device), self.number, self.links.into()];
                let words = [self.mode, self.user, self.group, 0];
                sixty_four(&numbers, words, &[self.special.into(), self.size, self.block.into(), self.blocks], times, 24)
            }
            Layout::Wide => vec![
                (0, u64::from(self.device).to_le_bytes().to_vec()),
                (12, [low(self.number), self.mode.to_le_bytes(), self.links.to_le_bytes(), self.user.to_le_bytes(), self.group.to_le_bytes(), self.special.to_le_bytes(), [0; 4]].concat()),
                (44, self.size.to_le_bytes().to_vec()),
                (52, self.block.to_le_bytes().to_vec()),
                (56, self.blocks.to_le_bytes().to_vec()),
                (64, halves),
                (88, self.number.to_le_bytes().to_vec()),
            ],
            Layout::Narrow => {
                if self.size > SMALL_END || self.links > 0xFFFF {
                    return Err(Errno::Overflow);
                }
                let words = [self.mode, self.links, self.user, self.group].map(half).concat();
                vec![(0, [&self.device.to_le_bytes()[..], &low(self.number), &words, &self.special.to_le_bytes(), &low(self.size), &self.block.to_le_bytes(), &low(self.blocks), &halves, &[0; 8]].concat())]
            }
        })
    }

    /// statx の 256 バイトの並び。
    ///
    /// # 契約
    /// - 後: 作った時刻は、頼まれた (`mask`) ときだけ、持つものだけが答える @test(sake-linux files_match_linux) @test(sake-linux-core inode::tests::statx_can_be_read_back)
    #[must_use]
    pub fn extended(&self, mask: u32) -> Vec<u8> {
        let (known, born) = match self.born {
            Some(born) if mask & BORN != 0 => (BASIC | BORN, born),
            Some(_) | None => (BASIC, Stamp::default()),
        };
        let field = |time: Stamp| [time.seconds.to_le_bytes(), u64::from(time.nanos).to_le_bytes()].concat();
        let mut bytes = [known.to_le_bytes(), self.block.to_le_bytes(), [0; 4], [0; 4], self.links.to_le_bytes(), self.user.to_le_bytes(), self.group.to_le_bytes(), self.mode.to_le_bytes()].concat();
        bytes.extend([self.number, self.size, self.blocks, 0].map(u64::to_le_bytes).concat());
        bytes.extend([self.accessed, born, self.changed, self.modified].map(field).concat());
        bytes.extend([self.special >> 8, self.special & 0xFF, 0, self.device].map(u32::to_le_bytes).concat());
        bytes.resize(256, 0);
        bytes
    }
}

/// 64 ビットのカーネルの stat の並び: 8 バイトの `numbers`、4 バイトの `words`、8 バイトの `rest`、三つの時刻、`spare` バイトの 0。
fn sixty_four(numbers: &[u64], words: [u32; 4], rest: &[u64], times: [Stamp; 3], spare: usize) -> Vec<Field> {
    let eights = |values: &[u64]| values.iter().flat_map(|value| value.to_le_bytes()).collect::<Vec<u8>>();
    let mut bytes = eights(numbers);
    bytes.extend(words.map(u32::to_le_bytes).concat());
    bytes.extend(eights(rest));
    bytes.extend(times.map(|time| [time.seconds.cast_unsigned(), time.nanos.into()].map(u64::to_le_bytes).concat()).concat());
    bytes.resize(bytes.len().saturating_add(spare), 0);
    vec![(0, bytes)]
}

/// 値の下の 32 ビット。
const fn low(value: u64) -> [u8; 4] {
    let [a, b, c, d, ..] = value.to_le_bytes();
    [a, b, c, d]
}

/// 値の下の 16 ビット。
const fn half(value: u32) -> [u8; 2] {
    let [a, b, ..] = value.to_le_bytes();
    [a, b]
}

#[cfg(test)]
mod tests;
