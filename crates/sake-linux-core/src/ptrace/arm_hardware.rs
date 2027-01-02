//! Arm64 のハードウェアのブレークポイントと監視点の組 (NT_ARM_HW_BREAK と NT_ARM_HW_WATCH、`struct user_hwdebug_state`) の値と
//! 当たりの判断 (arch/arm64/kernel/ptrace.c の `hw_break_get`・`hw_break_set` の答え)。CPU はブレークポイント 6 個と監視点
//! 4 個のもの。
//!
//! 当たりは命令の前に起きて、追う側がスロットを止めるまで何度でも起きる。子は持たず、execve で消え、PTRACE_DETACH では残る。

use super::hardware::{Span, Touch};
use crate::errno::Errno;

/// `struct user_hwdebug_state` のバイト数 (見出しと 16 スロット)。
pub const IMAGE_BYTES: usize = 264;
/// 見出しのバイト数。
const HEADER_BYTES: usize = 8;
/// 一つのスロットのバイト数 (番地 8、制御 4、詰め物 4)。
const SLOT_BYTES: usize = 16;
/// ブレークポイントの組の `dbg_info` (デバッグの版 8 と、6 個)。
const BREAK_INFORMATION: u32 = 0x0806;
/// 監視点の組の `dbg_info` (デバッグの版 8 と、4 個)。
const WATCH_INFORMATION: u32 = 0x0804;
/// 番地の上限。これ以上はカーネルの番地。
const LIMIT: u64 = 1 << 48;
/// 制御の欄の、EL0 の特権 (PAC)。
const USER: u32 = 2 << 1;

/// 組。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Bank {
    /// NT_ARM_HW_BREAK。
    Break,
    /// NT_ARM_HW_WATCH。
    Watch,
}

/// スロットの見るもの。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Watches {
    Execute,
    Loads,
    Stores,
    Both,
}

impl Watches {
    /// 制御の欄の向き (LSC)。
    const fn code(self) -> u32 {
        match self {
            Watches::Execute => 0,
            Watches::Loads => 1,
            Watches::Stores => 2,
            Watches::Both => 3,
        }
    }

    const fn sees(self, touch: Touch) -> bool {
        match (self, touch) {
            (Watches::Both, Touch::Read | Touch::Write) | (Watches::Loads, Touch::Read) | (Watches::Stores, Touch::Write) => true,
            (Watches::Execute, _) | (Watches::Loads, Touch::Write) | (Watches::Stores, Touch::Read) => false,
        }
    }
}

/// 使ったことのあるスロット。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Point {
    /// 書いた番地に、制御の欄で選んだ始めのバイトの位置を足したもの。
    address: u64,
    /// 選んだバイトの数のぶんの下位のビット (1 から 8 個)。
    bytes: u8,
    /// 揃えた番地から数えた、選んだバイト (BAS)。
    selected: u8,
    watches: Watches,
    enabled: bool,
}

impl Point {
    /// 番地を揃える境の下位のビット。
    const fn low(bank: Bank) -> u64 {
        match bank {
            Bank::Break => 3,
            Bank::Watch => 7,
        }
    }

    /// 始めて使うスロット。
    const fn fresh(bank: Bank) -> Point {
        Point { address: 0, bytes: 0x0F, selected: 0x0F, watches: match bank {
            Bank::Break => Watches::Execute,
            Bank::Watch => Watches::Stores,
        }, enabled: false }
    }

    /// 揃えた番地。
    const fn aligned(self, bank: Bank) -> u64 {
        self.address & !Point::low(bank)
    }

    /// 番地と長さから選ぶバイトを求め直す。カーネルの番地と、8 バイトをはみ出すバイトは置けない。
    fn checked(mut self, bank: Bank) -> Result<Point, Errno> {
        let offset = u32::try_from(self.address & Point::low(bank)).map_err(|_| Errno::Invalid)?;
        let shifted = u16::from(self.bytes).checked_shl(offset).ok_or(Errno::Invalid)?;
        self.selected = u8::try_from(shifted).map_err(|_| Errno::Invalid)?;
        if self.address >= LIMIT {
            return Err(Errno::Invalid);
        }
        Ok(self)
    }

    /// 制御の欄 `control` を置いた値。
    fn controlled(mut self, bank: Bank, control: u32) -> Result<Point, Errno> {
        self.enabled = control & 1 != 0;
        // (無効にする書き込みは、他の欄を見ない)
        if !self.enabled {
            return Ok(self);
        }
        let [selected, ..] = (control >> 5).to_le_bytes();
        let first = selected.trailing_zeros();
        // (選ぶバイトは 1 つ以上で、続いていること)
        let bytes = selected.checked_shr(first).ok_or(Errno::Invalid)?;
        if bytes & bytes.wrapping_add(1) != 0 {
            return Err(Errno::Invalid);
        }
        self.watches = match (bank, (control >> 3) & 3) {
            (Bank::Break, 0) => Watches::Execute,
            (Bank::Watch, 1) => Watches::Loads,
            (Bank::Watch, 2) => Watches::Stores,
            (Bank::Watch, 3) => Watches::Both,
            (Bank::Break | Bank::Watch, _) => return Err(Errno::Invalid),
        };
        // (ブレークポイントの長さは、いつも 4 バイト)
        self.bytes = match bank {
            Bank::Break => 0x0F,
            Bank::Watch => bytes,
        };
        self.address = self.address.wrapping_add(u64::from(first));
        self.checked(bank)
    }

    /// 読み直した制御の欄。
    fn control(self) -> u32 {
        u32::from(self.selected) << 5 | self.watches.code() << 3 | USER | u32::from(self.enabled)
    }
}

/// Arm64 のハードウェアのブレークポイントと監視点。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ArmHardware {
    breaks: [Option<Point>; 6],
    watches: [Option<Point>; 4],
}

impl ArmHardware {
    const fn slots(&self, bank: Bank) -> &[Option<Point>] {
        match bank {
            Bank::Break => &self.breaks,
            Bank::Watch => &self.watches,
        }
    }

    fn slot(&mut self, bank: Bank, index: usize) -> Result<&mut Option<Point>, Errno> {
        match bank {
            Bank::Break => self.breaks.get_mut(index),
            Bank::Watch => self.watches.get_mut(index),
        }
        .ok_or(Errno::NoSpace)
    }

    /// `bank` の組の像 (PTRACE_GETREGSET の答え)。
    ///
    /// # 契約
    /// - 後: `dbg_info` と、使ったスロットの揃えた番地と制御の欄。他は 0 @test(sake-linux-core ptrace::arm_hardware::tests::written_slots_read_back_aligned)
    #[must_use]
    pub fn image(&self, bank: Bank) -> Vec<u8> {
        let information = match bank {
            Bank::Break => BREAK_INFORMATION,
            Bank::Watch => WATCH_INFORMATION,
        };
        let mut bytes: Vec<u8> = information.to_le_bytes().into_iter().chain([0; 4]).collect();
        for point in self.slots(bank) {
            let (address, control) = match point {
                Some(point) => (point.aligned(bank), point.control()),
                None => (0, 0),
            };
            bytes.extend(address.to_le_bytes().into_iter().chain(control.to_le_bytes()).chain([0; 4]));
        }
        bytes.resize(IMAGE_BYTES, 0);
        bytes
    }

    /// PTRACE_SETREGSET の像の先頭 `bytes` を置く。見出しは読み飛ばし、スロットを順に番地、制御の欄と書く。
    ///
    /// # 契約
    /// - 拒む: 持つ数より後のスロットは ENOSPC、置けない番地と制御の欄は EINVAL。手前の書き込みは残る
    /// - 後: 書いた所まで置く @test(sake-linux-core ptrace::arm_hardware::tests::written_slots_read_back_aligned) @test(sake-linux-core ptrace::arm_hardware::tests::slots_beyond_the_cpu_have_no_space)
    pub fn write(&mut self, bank: Bank, bytes: &[u8]) -> Result<(), Errno> {
        let Some(slots) = bytes.get(HEADER_BYTES..) else { return Ok(()) };
        for (index, part) in slots.chunks(SLOT_BYTES).enumerate().take(16) {
            let mut address = [0; 8];
            address.iter_mut().zip(part).for_each(|(to, from)| *to = *from);
            let slot = self.slot(bank, index)?;
            // (番地を書けなくても、始めて使うスロットは作られる)
            let mut point = *slot.get_or_insert(Point::fresh(bank));
            point.address = u64::from_le_bytes(address);
            point = point.checked(bank)?;
            *slot = Some(point);
            let Some(control) = part.get(8..12).and_then(|bytes| <[u8; 4]>::try_from(bytes).ok()) else { break };
            *slot = Some(point.controlled(bank, u32::from_le_bytes(control))?);
        }
        Ok(())
    }

    /// 有効なスロットがあるか。
    ///
    /// # 契約
    /// - 後: 有効なスロットがあれば真 @test(sake-linux-core ptrace::arm_hardware::tests::disabled_slots_never_hit)
    #[must_use]
    pub fn armed(&self) -> bool {
        self.breaks.iter().chain(&self.watches).flatten().any(|point| point.enabled)
    }

    /// 番地 `at` の命令を始める前にブレークポイントに当たるか。
    ///
    /// # 契約
    /// - 後: 有効なブレークポイントの選んだバイトに `at` があれば真 @test(sake-linux-core ptrace::arm_hardware::tests::accesses_hit_the_selected_bytes)
    #[must_use]
    pub fn breaks_at(&self, at: u64) -> bool {
        self.breaks.iter().flatten().any(|point| point.enabled && first_selected(*point, Bank::Break, Span { at, length: 1 }).is_some())
    }

    /// `touch` の向きで `span` に触れると当たる監視点があれば、触れる監視されたバイトの中で一番下の番地 (`si_addr`)。
    ///
    /// # 契約
    /// - 後: 向きの合う有効な監視点の選んだバイトと重なれば、その一番下の番地 @test(sake-linux-core ptrace::arm_hardware::tests::accesses_hit_the_selected_bytes)
    #[must_use]
    pub fn watched(&self, touch: Touch, span: Span) -> Option<u64> {
        let mut lowest: Option<u64> = None;
        for point in self.watches.iter().flatten() {
            if point.enabled && point.watches.sees(touch) && let Some(at) = first_selected(*point, Bank::Watch, span) {
                lowest = Some(lowest.map_or(at, |other| other.min(at)));
            }
        }
        lowest
    }
}

/// `span` の中の、`point` の選んだ一番下のバイトの番地。
fn first_selected(point: Point, bank: Bank, span: Span) -> Option<u64> {
    let mut address = point.aligned(bank);
    let mut rest = point.selected;
    while rest != 0 {
        if rest & 1 != 0 && address >= span.at && address < span.at.saturating_add(span.length) {
            return Some(address);
        }
        address = address.saturating_add(1);
        rest >>= 1;
    }
    None
}

#[cfg(test)]
mod tests;
