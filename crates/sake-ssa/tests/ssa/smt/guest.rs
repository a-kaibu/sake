//! 試験のゲストの機械語から作ったブロックの試験。

use sake_cpu::exec::BlockLimit;
use sake_ssa::ir::Block;
use sake_ssa::lift::lift;
use sake_ssa::simplify::simplify;
use super::{all_equivalent};

pub(super) fn u16_at(image: &[u8], at: usize) -> usize {
    usize::from(u16::from_le_bytes(image[at..at.checked_add(2).unwrap()].try_into().unwrap()))
}

pub(super) fn u32_at(image: &[u8], at: usize) -> u32 {
    u32::from_le_bytes(image[at..at.checked_add(4).unwrap()].try_into().unwrap())
}

/// PE の .text の (アドレス、内容)。
pub(super) fn text(image: &[u8]) -> sake_harness::Code<'_> {
    let pe = usize::try_from(u32_at(image, 0x3C)).unwrap();
    let sections = u16_at(image, pe.checked_add(6).unwrap());
    let optional = u16_at(image, pe.checked_add(20).unwrap());
    let image_base = u32_at(image, pe.checked_add(24 + 28).unwrap());
    let table = pe.checked_add(24).unwrap().checked_add(optional).unwrap();
    for index in 0..sections {
        let at = table.checked_add(index.checked_mul(40).unwrap()).unwrap();
        if &image[at..at.checked_add(5).unwrap()] == b".text" {
            let rva = u32_at(image, at.checked_add(12).unwrap());
            let size = usize::try_from(u32_at(image, at.checked_add(16).unwrap())).unwrap();
            let raw = usize::try_from(u32_at(image, at.checked_add(20).unwrap())).unwrap();
            let bytes = &image[raw..raw.checked_add(size).unwrap()];
            return sake_harness::Code { base: image_base.checked_add(rva).unwrap(), bytes };
        }
    }
    panic!(".text が無い");
}

/// 試験用の実行ファイルのコードを先頭から区切ったブロック (ブロックの次の命令から次のブロック) のうち、
/// 二つ以上の命令のもの。
pub(super) fn guest_blocks() -> Vec<(String, Block)> {
    let mut blocks = Vec::new();
    for (name, image) in [("headless", sake_testkit::HEADLESS), ("gdi", sake_testkit::GDI), ("ddraw", sake_testkit::DDRAW)] {
        let mut text = text(image);
        let end = text.base.checked_add(u32::try_from(text.bytes.len()).unwrap()).unwrap();
        let mut at = text.base;
        while at < end {
            let block = lift(&mut text, at, None, BlockLimit::MAX);
            // 次のブロックは、このブロックの後の命令 (持ち上げなかった命令は飛ばす) から。
            let mut next = at;
            for _ in 0..block.steps.len().max(1) {
                next = match sake_cpu::exec::fetch_decode(&mut text, next) {
                    Ok(inst) => next.checked_add(u32::from(inst.len)).unwrap(),
                    Err(_) => next.checked_add(1).unwrap(),
                };
            }
            if block.steps.len() > 1 {
                blocks.push((format!("{name} {at:#x}"), block));
            }
            at = next;
        }
    }
    blocks
}

/// 試験用の実行ファイルのコードのブロックで、簡約の前後は同値である。
#[test]
pub(super) fn simplify_is_equivalent_on_guest_code() {
    let pairs: Vec<(String, Block, Block)> = guest_blocks().into_iter().map(|(name, block)| {
        let simple = simplify(&block);
        (name, block, simple)
    }).collect();
    assert!(pairs.len() > 300, "ブロックが {} 個しか無い", pairs.len());
    all_equivalent(&pairs);
}
