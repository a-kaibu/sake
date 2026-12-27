//! セレクターをセグメントのレジスタへ読み込む。

use sake_cpu::inst::AddrSize;
use sake_cpu::segmented::{Exception, Rights, SegReg, Segment};
use sake_win16::selector::{Descriptor, Usage};

/// 何も指さないセレクター (0 から 3) を入れた、使えないセグメント。
const fn unusable(selector: u16) -> Segment {
    Segment { selector, base: 0, limit: 0, size: AddrSize::A16, rights: Rights::Unusable }
}

/// セグメントのレジスタ `reg` へ、`descriptor` を指すセレクター `selector` を読み込んだ中身。
///
/// # 契約
/// - 拒む: 配っていないセレクターか、レジスタに入れられない種類なら例外
/// - 後: セグメントの基底・上限・種類 @test(a_register_takes_only_its_kind)
pub const fn loaded(reg: SegReg, selector: u16, descriptor: Option<Descriptor>) -> Result<Segment, Exception> {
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

#[cfg(test)]
mod tests;
