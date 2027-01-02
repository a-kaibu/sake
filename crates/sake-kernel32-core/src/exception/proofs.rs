//! 配送の状態のバイトの並びの、任意の値についての性質。

use super::block::{BLOCK_CALL, BLOCK_DISPATCHER, BLOCK_POINTERS, Block, Kind, Stage};

/// 配送の状態は、置いた番地で読めば元に戻り、ハンドラの枠・配送の文脈・記録と CONTEXT の組は契約の位置にある。任意の状態と番地。
#[kani::proof]
#[kani::unwind(29)]
fn seh_block_round_trip() {
    let kind = match kani::any::<u8>() { 0 => Kind::Exception, 1 => Kind::Unwind, 2 => Kind::Final, 3 => Kind::Called, 4 => Kind::WideText, 5 => Kind::Fatal, 6 => Kind::Guard, _other => Kind::AnsiText };
    let stage = match kani::any::<u8>() { 0 => Stage::Handler, 1 => Stage::Filter, 2 => Stage::Vectored, _other => Stage::Continuing };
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

/// 文字列の例外の記録は、旗が 0 で、一つ目は UTF-16 と ANSI、二つ目は ANSI の、単位の数と番地の組を順に持つ。任意の番地と数。
#[kani::proof]
#[kani::unwind(17)]
fn seh_print_records() {
    use super::print::{Text, text_record};
    let [code, address, wide, units, ansi, bytes]: [u32; 6] = kani::any();
    let (first, second) = (Text { at: wide, count: units }, Text { at: ansi, count: bytes });
    let both = text_record(code, address, first, Some(second));
    let one = text_record(code, address, second, None);
    for record in [both, one] {
        assert_eq!([record.code, record.flags, record.record, record.address], [code, 0, 0, address]);
        assert!(record.info[4..].iter().all(|word| *word == 0));
    }
    assert_eq!((both.params, one.params), (4, 2));
    assert_eq!(both.info[..4], [units, wide, bytes, ansi]);
    assert_eq!(one.info[..4], [bytes, ansi, 0, 0]);
}

/// UnhandledExceptionFilter の答えは -1 か 1 だけで、-1 は関数が -1 を答えたときだけ。任意の答え。
#[kani::proof]
#[kani::unwind(1)]
fn unhandled_filter_answer() {
    let value: i32 = kani::any();
    let answer = super::calls::unhandled(value.cast_unsigned()).cast_signed();
    assert_eq!(answer, if value == -1 { -1 } else { 1 });
}
