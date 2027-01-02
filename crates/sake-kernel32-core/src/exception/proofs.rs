//! 配送の状態のバイトの並びと、CONTEXT の部分の範囲 (`part`) の、任意の値についての性質。

use super::block::{BLOCK_CALL, BLOCK_DISPATCHER, BLOCK_POINTERS, Block, Kind, Stage};
use super::context::part;
use super::record::{ExceptionRecord, recorded};
use super::trap::Stopped;
use sake_cpu::f80::Exceptions;
use sake_cpu::fpu::FloatPending;
use sake_cpu::inst::Trap;
use sake_win64::context::Record;
use sake_winapi::exception::{Detail, Exception, Touch, Violation};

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

/// 0x3F までの一つの旗だけが範囲を持ち、範囲は語の境で CONTEXT の中にあって、旗の欄と重ならず、互いに重ならない。
#[kani::proof]
#[kani::unwind(1)]
fn context_part_ranges() {
    let flag: u32 = kani::any();
    let other: u32 = kani::any();
    match part(flag) {
        Some((from, to)) => {
            assert!(flag & 0x3F == flag && flag.count_ones() == 1);
            assert!(from >= 4 && from < to && to <= 716 && from % 4 == 0 && to % 4 == 0);
            if let Some((start, end)) = part(other)
                && flag != other
            {
                assert!(to <= start || end <= from);
            }
        }
        None => assert!(flag & 0x3F != flag || flag.count_ones() != 1),
    }
}

/// 隠していない例外のどの組も、x87 は順の表で最初に当たる番号、SSE は計算の前に見つかるものがあるかで決まる番号になり、場所は命令のまま。
#[kani::proof]
#[kani::unwind(8)]
fn trap_numbers() {
    let (eip, mxcsr): (u32, u32) = (kani::any(), kani::any());
    let bits: u16 = kani::any();
    let unmasked = Exceptions::from_bits(bits);
    let stack_fault: bool = kani::any();
    let float = Stopped { eip, trap: Trap::FloatError(FloatPending { unmasked, stack_fault }), mxcsr }.exception().unwrap();
    let invalid = if stack_fault { 0xC000_0092 } else { 0xC000_0090 };
    let order = [(0x01, invalid), (0x04, 0xC000_008E), (0x02, 0xC000_0090), (0x08, 0xC000_0091), (0x10, 0xC000_0093)];
    let expected = order.iter().find(|(flag, _)| bits & flag != 0).map_or(0xC000_008F, |(_, code)| *code);
    assert!(float == Exception { code: expected, eip, detail: Detail::Plain });
    let simd = Stopped { eip, trap: Trap::SimdError(unmasked), mxcsr }.exception().unwrap();
    assert!(simd == Exception { code: if bits & 0x07 == 0 { 0xC000_02B4 } else { 0xC000_02B5 }, eip, detail: Detail::Simd { mxcsr } });
}

/// x64 の記録から読む例外は、置いた例外と同じ番号と番地で、アクセス違反なら触れ方とアドレスも同じ。
#[kani::proof]
#[kani::unwind(16)]
fn wide_records_read_back() {
    let access = match kani::any::<u8>() { 0 => Touch::Read, 1 => Touch::Write, _other => Touch::Execute };
    let detail = if kani::any() { Detail::Access(Violation { addr: kani::any(), access }) } else { Detail::Plain };
    let code = if detail == Detail::Plain { kani::any() } else { 0xC000_0005 };
    let exception = Exception { code, eip: kani::any(), detail };
    let record = ExceptionRecord::of(exception);
    let wide = Record { code: record.code, flags: record.flags, address: u64::from(record.address), count: record.params, information: record.info.map(u64::from) };
    assert!(recorded(&wide) == exception);
}
