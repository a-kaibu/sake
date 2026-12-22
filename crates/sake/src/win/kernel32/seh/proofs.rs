//! 配送の状態のバイトの並びの、任意の値についての性質。

use super::{BLOCK_CALL, BLOCK_DISPATCHER, BLOCK_POINTERS, Block, Kind, Stage};

/// 配送の状態は、置いた番地で読めば元に戻り、ハンドラの枠・配送の文脈・記録と CONTEXT の組は契約の位置にある。任意の状態と番地。
#[kani::proof]
#[kani::unwind(29)]
fn seh_block_round_trip() {
    let kind = match kani::any::<u8>() { 0 => Kind::Exception, 1 => Kind::Unwind, 2 => Kind::Final, 3 => Kind::Called, _other => Kind::Fatal };
    let stage = if kani::any() { Stage::Handler } else { Stage::Filter };
    let block = Block {
        kind,
        stage,
        record: kani::any(),
        context: kani::any(),
        current: kani::any(),
        nested: kani::any(),
        dispatcher: kani::any(),
        target: kani::any(),
        pointers: kani::any(),
        frame: kani::any(),
        origin: kani::any(),
        call: kani::any(),
    };
    let at: u32 = kani::any();
    let bytes = block.bytes(at);
    assert!(Block::from_bytes(&bytes, at) == Some(block));
    let word = |offset: u32| {
        let start = offset as usize;
        u32::from_le_bytes([bytes[start], bytes[start + 1], bytes[start + 2], bytes[start + 3]])
    };
    // ハンドラは EBP の指す枠から戻り先・四つの引数・ハンドラを読む。
    let slot: u32 = kani::any();
    kani::assume(slot < 7);
    assert_eq!(word(BLOCK_CALL + 4 * slot), block.call[slot as usize]);
    assert_eq!(word(BLOCK_DISPATCHER), block.dispatcher);
    assert_eq!((word(BLOCK_POINTERS), word(BLOCK_POINTERS + 4)), (block.pointers[0], block.pointers[1]));
}
