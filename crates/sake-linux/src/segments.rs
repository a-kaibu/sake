//! スレッドごとの記憶域の記述子 (set_thread_area・get_thread_area) と、セレクタの指す記述子。
//!
//! 64 ビットのカーネルの記述子の表 (GDT) のうち、利用者が書けるのは三つだけで、他の番号はカーネルが決めている。

use sake_cpu::Cpu;
use sake_cpu::segment::is_empty;
use sake_cpu::segmented::SegReg;

use crate::errno::Errno;

/// 利用者が書ける最初の番号 (GDT_ENTRY_TLS_MIN)。
const FIRST: u32 = 12;
/// 利用者が書ける記述子の数。
const ENTRIES: usize = 3;
/// user_desc のバイト数。
pub const RECORD: usize = 16;
/// 空いた番号を選ばせる番号。
const ANY: u32 = u32::MAX;
/// 限界の 20 ビット。
const LIMIT: u32 = 0xF_FFFF;

/// user_desc の旗: 32 ビットのセグメント。
const WIDE: u32 = 1;
/// user_desc の旗: 種類 (0 は上へ伸びるデータ、1 は下へ伸びるデータ、2 と 3 はコード)。
const CONTENTS: u32 = 6;
/// user_desc の旗: 書けない。
const READ_ONLY: u32 = 8;
/// user_desc の旗: 限界をページで数える。
const PAGES: u32 = 0x10;
/// user_desc の旗: 無い。
const ABSENT: u32 = 0x20;
/// user_desc の旗の全て (i386 のプログラムはこの上のビットに意味を持たせない)。
const FLAGS: u32 = 0x7F;

/// i386 の user_desc の四つの語。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct UserDesc {
    /// 記述子の番号。
    pub entry: u32,
    /// 基底。
    pub base: u32,
    /// 限界。
    pub limit: u32,
    /// 旗。
    pub flags: u32,
}

impl UserDesc {
    /// メモリの並びから読む。
    ///
    /// # 契約
    /// - 後: 小さい順の四つの語 @test(thread_areas_match_linux)
    #[must_use]
    #[flux_rs::spec(fn(&[u8; _]) -> UserDesc)]
    pub const fn read(bytes: &[u8; RECORD]) -> UserDesc {
        let [e0, e1, e2, e3, b0, b1, b2, b3, l0, l1, l2, l3, f0, f1, f2, f3] = *bytes;
        UserDesc { entry: u32::from_le_bytes([e0, e1, e2, e3]), base: u32::from_le_bytes([b0, b1, b2, b3]), limit: u32::from_le_bytes([l0, l1, l2, l3]), flags: u32::from_le_bytes([f0, f1, f2, f3]) }
    }

    /// メモリの並び。
    ///
    /// # 契約
    /// - 後: 四つの語を小さい順に並べたもの @test(thread_areas_match_linux)
    ///
    /// 篩型で絞らない: 語はどの値でも (並べるだけ)
    #[must_use]
    #[flux_rs::spec(fn(Self) -> Vec<u8>)]
    pub fn bytes(self) -> Vec<u8> {
        [self.entry, self.base, self.limit, self.flags].into_iter().flat_map(u32::to_le_bytes).collect()
    }
}

/// 書いた記述子。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Descriptor {
    base: u32,
    /// 限界 (20 ビット)。
    limit: u32,
    /// user_desc の旗 (7 ビット)。
    flags: u32,
}

impl Descriptor {
    /// 32 ビットの番地の全てを読み書きできるか。
    ///
    /// # 契約
    /// - 後: 限界が 4 GiB で、上へ伸びる、書けるデータなら `true`
    const fn whole(self) -> bool {
        self.limit == LIMIT && self.flags & PAGES != 0 && self.flags & (CONTENTS | READ_ONLY) == 0
    }
}

/// セレクタを読み込めない理由。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Refused {
    /// CPU が断る (#GP)。
    Protection,
    /// 読み込めるが、限界・書き込みの禁止・平らでない DS など、番地の全てを同じに読み書きできないセグメント。
    Partial,
}

/// 記述子を書いて読み直したセグメント。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Reloaded {
    /// どれも、番地の全てを同じに読み書きできる (指しているものが無い場合を含む)。
    Whole,
    /// 番地の全てを同じに読み書きできないものがある。
    Partial,
}

/// 一つのスレッドの記述子。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Segments {
    entries: [Option<Descriptor>; ENTRIES],
}

/// 番号 `entry` の記述子の、表の中の位置。
///
/// # 契約
/// - 拒む: 利用者が書けない番号なら EINVAL
/// - 後: 番号 12 から 14 の位置 0 から 2
#[flux_rs::spec(fn(u32) -> Result<usize{v: v < 3}, Errno>)]
const fn slot(entry: u32) -> Result<usize, Errno> {
    match entry {
        12 => Ok(0),
        13 => Ok(1),
        14 => Ok(2),
        _ => Err(Errno::Invalid),
    }
}

impl Segments {
    /// set_thread_area の番号の選び方と検査。書く前に、選んだ番号を利用者へ返すため、書くのは [`Segments::write`]。
    ///
    /// # 契約
    /// - 拒む: 32 ビットの在るデータでも、空にする形でもなければ EINVAL。番号を選ばせて空きが無ければ ESRCH
    /// - 後: 書く番号 (選ばせたなら、空いている最も小さい番号)。利用者の書けない番号もそのまま返す @test(thread_areas_match_linux)
    ///
    /// 篩型で絞らない: 番号はどの値でも ([`Segments::write`] が確かめる)
    #[flux_rs::spec(fn(&Self, UserDesc) -> Result<u32, Errno>)]
    pub fn choose(&self, desc: UserDesc) -> Result<u32, Errno> {
        let usable = desc.flags & WIDE != 0 && desc.flags & CONTENTS <= 2 && desc.flags & ABSENT == 0;
        if !usable && !clears(desc) {
            return Err(Errno::Invalid);
        }
        if desc.entry != ANY {
            return Ok(desc.entry);
        }
        self.entries.iter().zip(FIRST..).find(|(entry, _)| entry.is_none()).map(|(_, number)| number).ok_or(Errno::NoProcess)
    }

    /// 番号 `entry` に `desc` を書き、その番号を指しているセグメントレジスタを読み直す。
    ///
    /// # 契約
    /// - 拒む: 利用者が書けない番号なら EINVAL (何も変えない)
    /// - 後: 記述子が `desc` (空にする形なら空)。特権 3 のその番号を指す FS・GS は新しい基底を持ち、空になったなら空のセレクタになる。読み直したセグメントが番地の全てを同じに読み書きできなければ `Partial` @test(thread_areas_match_linux)
    /// - 変える: cpu, self
    /// - 失敗: 何も変えない @test(thread_areas_match_linux)
    ///
    /// 篩型で絞らない: 番号はどの値でも (書けない番号は拒む)
    #[flux_rs::spec(fn(&mut Self, &mut Cpu, u32, UserDesc) -> Result<Reloaded, Errno>)]
    pub fn write(&mut self, cpu: &mut Cpu, entry: u32, desc: UserDesc) -> Result<Reloaded, Errno> {
        let at = slot(entry)?;
        let written = if clears(desc) { None } else { Some(Descriptor { base: desc.base, limit: desc.limit & LIMIT, flags: desc.flags & FLAGS }) };
        if let Some(place) = self.entries.get_mut(at) {
            *place = written;
        }
        for sreg in [SegReg::Ds, SegReg::Es, SegReg::Fs, SegReg::Gs] {
            let selector = cpu.selectors.get(sreg);
            if u32::from(selector) != entry << 3 | 3 {
                continue;
            }
            match self.resolve(sreg, selector).or_else(|refused| match refused {
                // 読み直しが断られたら、カーネルは空のセレクタにする。
                Refused::Protection => self.resolve(sreg, 0),
                Refused::Partial => Err(Refused::Partial),
            }) {
                Ok(base) => cpu.set_segment(sreg, if written.is_some() { selector } else { 0 }, base),
                Err(Refused::Protection | Refused::Partial) => return Ok(Reloaded::Partial),
            }
        }
        Ok(Reloaded::Whole)
    }

    /// get_thread_area の答え。
    ///
    /// # 契約
    /// - 拒む: 利用者が書けない番号なら EINVAL
    /// - 後: 番号 `entry` に書いた記述子。空なら、書けず、無い、という旗だけの記述子 @test(thread_areas_match_linux)
    ///
    /// 篩型で絞らない: 番号はどの値でも (書けない番号は拒む)
    #[flux_rs::spec(fn(&Self, u32) -> Result<UserDesc, Errno>)]
    pub fn read(&self, entry: u32) -> Result<UserDesc, Errno> {
        let at = slot(entry)?;
        Ok(match self.entries.get(at).copied().flatten() {
            Some(Descriptor { base, limit, flags }) => UserDesc { entry, base, limit, flags },
            None => UserDesc { entry, base: 0, limit: 0, flags: READ_ONLY | ABSENT },
        })
    }

    /// `sreg` へ読み込む `selector` の基底。
    ///
    /// # 契約
    /// - 拒む: 利用者の使えない記述子か、SS に使えない記述子なら `Protection`。番地の全てを同じに読み書きできなければ `Partial`
    /// - 後: 記述子の基底 (空のセレクタなら 0) @test(thread_areas_match_linux)
    ///
    /// 篩型で絞らない: セレクタはどの値でも (ゲストが決める)
    #[flux_rs::spec(fn(&Self, SegReg, u16) -> Result<u32, Refused>)]
    pub fn resolve(&self, sreg: SegReg, selector: u16) -> Result<u32, Refused> {
        let based = matches!(sreg, SegReg::Fs | SegReg::Gs);
        let stack = sreg == SegReg::Ss;
        if is_empty(selector) {
            return if based { Ok(0) } else if stack { Err(Refused::Protection) } else { Err(Refused::Partial) };
        }
        // プロセスごとの表 (LDT) は無い。SS は特権 3 で読み込まなければならない。
        if selector & 4 != 0 || (stack && selector & 3 != 3) {
            return Err(Refused::Protection);
        }
        let entry = u32::from(selector >> 3);
        match entry {
            // 利用者のコード (32 ビットと 64 ビット) と、CPU の番号を限界に持つデータ: 読めるが書けない。
            4 | 6 | 15 => Err(if stack { Refused::Protection } else { Refused::Partial }),
            // 利用者のデータ。
            5 => Ok(0),
            _ => {
                let descriptor = slot(entry).ok().and_then(|at| self.entries.get(at).copied().flatten()).ok_or(Refused::Protection)?;
                if stack && descriptor.flags & READ_ONLY != 0 {
                    return Err(Refused::Protection);
                }
                if descriptor.whole() && (based || descriptor.base == 0) { Ok(descriptor.base) } else { Err(Refused::Partial) }
            }
        }
    }
}

/// 記述子を空にする形か (LDT_empty・LDT_zero)。
///
/// # 契約
/// - 後: 基底と限界が 0 で、旗が 0 か、書けない・無いの二つだけなら `true` @test(thread_areas_match_linux)
const fn clears(desc: UserDesc) -> bool {
    let flags = desc.flags & FLAGS;
    desc.base == 0 && desc.limit == 0 && (flags == 0 || flags == READ_ONLY | ABSENT)
}
