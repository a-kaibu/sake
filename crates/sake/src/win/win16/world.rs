//! 16 ビットの実行器から見た CPU の外: ゲストのメモリと、セレクターの表。

use sake_cpu::exec::{Bus, MemFault};
use sake_cpu::inst::AddrSize;
use sake_cpu::segmented::{Exception, Mode, Rights, SegReg, Segment, World};
use sake_cpu::Width;
use sake_win16::selector::{Descriptor, Usage};

use crate::mem::Memory;
use crate::win::Windows;

/// 16 ビットのタスクの CPU の外。
pub(crate) struct World16<'a, 'm> {
    pub(crate) memory: Memory<'m>,
    pub(crate) win: &'a Windows,
}

/// 何も指さないセレクター (0 から 3) を入れた、使えないセグメント。
///
/// # 契約
/// - 後: 読み書きすると一般保護例外になるセグメント
///
/// 篩型で絞らない: 値はどれでも (合わなければ拒むか、写すだけ)
#[flux_rs::spec(fn(u16) -> Segment)]
const fn unusable(selector: u16) -> Segment {
    Segment { selector, base: 0, limit: 0, size: AddrSize::A16, rights: Rights::Unusable }
}

/// セグメントのレジスタ `reg` へ、`descriptor` を指すセレクター `selector` を読み込んだ中身。
///
/// # 契約
/// - 拒む: 配っていないセレクターか、レジスタに入れられない種類なら例外
/// - 後: セグメントの基底・上限・種類 @test(sake::win16 a_task_starts_with_its_registers)
///
/// 篩型で絞らない: 値はどれでも (合わなければ拒むか、写すだけ)
#[flux_rs::spec(fn(SegReg, u16, Option<Descriptor>) -> Result<Segment, Exception>)]
pub(super) const fn loaded(reg: SegReg, selector: u16, descriptor: Option<Descriptor>) -> Result<Segment, Exception> {
    let refused = Exception::Protection(selector & !3);
    let Some(Descriptor { base, last, usage }) = descriptor else {
        return match reg {
            SegReg::Ds | SegReg::Es | SegReg::Fs | SegReg::Gs if selector < 4 => Ok(unusable(selector)),
            SegReg::Ds | SegReg::Es | SegReg::Fs | SegReg::Gs | SegReg::Cs | SegReg::Ss => Err(refused),
        };
    };
    let rights = match (usage, reg) {
        (Usage::Code, SegReg::Ss) | (Usage::Data, SegReg::Cs) => return Err(refused),
        (Usage::Code, _) => Rights::Code { readable: true },
        (Usage::Data, _) => Rights::Data { writable: true, down: false },
    };
    Ok(Segment { selector, base, limit: last, size: AddrSize::A16, rights })
}

impl Bus for World16<'_, '_> {
    /// `addr` からのバイト。
    ///
    /// # 契約
    /// - 拒む: 読めなければメモリの失敗
    /// - 後: `addr` からのバイト
    /// - 変える: self, out
    /// - 失敗: 変えうる self, out — 読めた所まで写す
    ///
    /// 篩型で絞らない: 値はどれでも (合わなければ拒むか、写すだけ)
    #[flux_rs::spec(fn(&mut Self, u32, &mut [u8]) -> Result<(), MemFault>)]
    fn load(&mut self, addr: u32, out: &mut [u8]) -> Result<(), MemFault> {
        self.memory.load(addr, out)
    }

    /// `addr` からのバイト。
    ///
    /// # 契約
    /// - 拒む: 実行できなければメモリの失敗
    /// - 後: `addr` からのバイト
    /// - 変える: self, out
    /// - 失敗: 変えうる self, out — 読めた所まで写す
    ///
    /// 篩型で絞らない: 値はどれでも (合わなければ拒むか、写すだけ)
    #[flux_rs::spec(fn(&mut Self, u32, &mut [u8]) -> Result<(), MemFault>)]
    fn fetch(&mut self, addr: u32, out: &mut [u8]) -> Result<(), MemFault> {
        self.memory.fetch(addr, out)
    }

    /// `addr` から `data` が並ぶ。
    ///
    /// # 契約
    /// - 拒む: 書けなければメモリの失敗
    /// - 後: `addr` から `data` が並ぶ
    /// - 変える: self
    /// - 失敗: 変えうる self — 書けた所まで残る
    ///
    /// 篩型で絞らない: 値はどれでも (合わなければ拒むか、写すだけ)
    #[flux_rs::spec(fn(&mut Self, u32, &[u8]) -> Result<(), MemFault>)]
    fn store(&mut self, addr: u32, data: &[u8]) -> Result<(), MemFault> {
        self.memory.store(addr, data)
    }
}

impl World for World16<'_, '_> {
    /// 利用者。
    ///
    /// # 契約
    /// - 後: 利用者
    ///
    /// 篩型で絞らない: 値はどれでも (合わなければ拒むか、写すだけ)
    #[flux_rs::spec(fn(&Self) -> Mode)]
    fn mode(&self) -> Mode {
        Mode::User
    }

    /// [`loaded`] のセグメント。
    ///
    /// # 契約
    /// - 拒む: [`loaded`] の拒むものなら例外
    /// - 後: [`loaded`] のセグメント
    /// - 変える: なし
    ///
    /// 篩型で絞らない: 値はどれでも (合わなければ拒むか、写すだけ)
    #[flux_rs::spec(fn(&mut Self, SegReg, u16, Segment) -> Result<Segment, Exception>)]
    fn select(&mut self, reg: SegReg, selector: u16, _now: Segment) -> Result<Segment, Exception> {
        loaded(reg, selector, self.win.descriptor(selector))
    }

    /// 何もつながっていない口の値 (全ての桁が 1)。
    ///
    /// # 契約
    /// - 後: 何もつながっていない口の値 (全ての桁が 1)
    /// - 変える: なし
    ///
    /// 篩型で絞らない: 値はどれでも (合わなければ拒むか、写すだけ)
    #[flux_rs::spec(fn(&mut Self, u16, Width) -> u32)]
    fn input(&mut self, _port: u16, width: Width) -> u32 {
        width.mask()
    }

    /// 何も起きない。
    ///
    /// # 契約
    /// - 後: 何も起きない
    /// - 変える: なし
    ///
    /// 篩型で絞らない: 値はどれでも (合わなければ拒むか、写すだけ)
    #[flux_rs::spec(fn(&mut Self, u16, Width, u32))]
    fn output(&mut self, _port: u16, _width: Width, _value: u32) {}
}
