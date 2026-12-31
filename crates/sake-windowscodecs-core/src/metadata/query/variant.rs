//! 見つかった値の PROPVARIANT。

use sake_winapi::word::Word;
use sake_core::end::Broken;
use sake_image::Value;
use sake_save::Save;
use sake_winapi::guest::{Guest, Va};
use sake_winapi::step::{Answer, Halt, Step};

use super::{Next, State, Stepped, Wanted};
use crate::refusal::Refusal;

/// VT_UNKNOWN。
pub(super) const VT_UNKNOWN: u8 = 13;
/// VT_VECTOR の、PROPVARIANT の二つ目のバイト。
pub(super) const VECTOR: u8 = 0x10;

/// 値のブロックを置いた後に書く PROPVARIANT。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct Head {
    /// 種類。
    pub kind: u8,
    /// 数。`None` ならブロックの番地が一つ目の語。
    pub count: Option<u32>,
    /// 並び。
    pub many: bool,
}

/// PROPVARIANT の値の二つの語。
#[derive(Clone, Copy, Debug)]
pub struct Words {
    /// 一つ目の語。
    pub first: u32,
    /// 二つ目の語。
    pub second: u32,
}

/// 種類 `kind` と二つの語の PROPVARIANT。
///
/// # 契約
/// - 後: 種類・0 の予約・値の 16 バイト @kani(wic_variants_keep_their_words) @test(sake::guests wicmeta::the_default_host_matches_windows)
#[must_use]
pub const fn laid(kind: u8, words: Words) -> [u8; 16] {
    let ([a, b, c, d], [e, f, g, h]) = (words.first.to_le_bytes(), words.second.to_le_bytes());
    [kind, 0, 0, 0, 0, 0, 0, 0, a, b, c, d, e, f, g, h]
}

/// 並びの種類にする。
///
/// # 契約
/// - 後: 種類に VT_VECTOR を足した PROPVARIANT @kani(wic_variants_keep_their_words) @test(sake::guests wicmeta::the_default_host_matches_windows)
#[must_use]
pub const fn vector(laid: [u8; 16]) -> [u8; 16] {
    let [kind, _, c, d, e, f, g, h, i, j, k, l, m, n, o, p] = laid;
    [kind, VECTOR, c, d, e, f, g, h, i, j, k, l, m, n, o, p]
}

/// 呼んだプログラムの番地の幅の PROPVARIANT。x64 は 24 バイトで、数とブロックの番地を持つ値 (`counted`) は番地が 16 バイト目に来る。
///
/// # 契約
/// - 後: 32 ビットは `laid` のまま。x64 は後ろに 8 バイトの 0 を足し、`counted` なら番地の 4 バイトを 16 バイト目へ移す @test(sake_windowscodecs_core::metadata::query::tests::a_counted_value_keeps_its_address_past_the_padding) @test(sake::guests x64wicmeta::the_default_host_matches_windows)
#[must_use]
pub fn shaped(laid: [u8; 16], counted: bool, word: Word) -> Vec<u8> {
    let [a, b, c, d, e, f, g, h, i, j, k, l, m, n, o, p] = laid;
    match word {
        Word::Narrow => laid.to_vec(),
        Word::Wide if counted => vec![a, b, c, d, e, f, g, h, i, j, k, l, 0, 0, 0, 0, m, n, o, p, 0, 0, 0, 0],
        Word::Wide => vec![a, b, c, d, e, f, g, h, i, j, k, l, m, n, o, p, 0, 0, 0, 0, 0, 0, 0, 0],
    }
}

/// 書く所の PROPVARIANT が VT_EMPTY か (NULL は書かないので調べない)。
pub(super) fn vacant(guest: &mut Guest<'_>, out: Va) -> Result<Result<(), Refusal>, Halt> {
    let kind: [u8; 2] = if out.get() == 0 { [0; 2] } else { guest.read(out)? };
    Ok(if kind == [0; 2] { Ok(()) } else { Err(Refusal::InvalidArgument) })
}

/// 長さを PROPVARIANT の数にする。
fn count(len: usize) -> Result<u32, Halt> {
    u32::try_from(len).map_err(|_| Halt::Broken(Broken::State("値の長さが 32 ビットに収まらない")))
}

/// 値の PROPVARIANT。文字列と並びはブロックを頼む。
pub(super) fn varied(mut state: State<'_>, out: Va, value: Value) -> Stepped {
    let done = |state: &mut State<'_>, bytes: [u8; 16]| -> Stepped {
        state.guest.write(out, &shaped(bytes, false, state.word))?;
        Ok(Step::Done(Answer::new(0)))
    };
    let placing = |bytes: Vec<u8>, head: Head| Ok(Step::Ask(Wanted::Place(bytes), Next::Placed { out, head }));
    match value {
        Value::Empty => done(&mut state, laid(0, Words { first: 0, second: 0 })),
        Value::Flag(flag) => done(&mut state, laid(11, Words { first: u32::from(flag), second: 0 })),
        Value::Byte(byte) => done(&mut state, laid(17, Words { first: u32::from(byte), second: 0 })),
        Value::Short(word) => done(&mut state, laid(18, Words { first: u32::from(word), second: 0 })),
        Value::Long(long) => done(&mut state, laid(19, Words { first: long, second: 0 })),
        Value::Text(text) => placing([text.as_slice(), &[0]].concat(), Head { kind: 30, count: None, many: false }),
        Value::Wide(units) => placing(units.iter().chain([&0]).flat_map(|unit| unit.to_le_bytes()).collect(), Head { kind: 31, count: None, many: false }),
        Value::Blob(bytes) => {
            let head = Head { kind: 65, count: Some(count(bytes.len())?), many: false };
            placing(bytes, head)
        }
        Value::Bytes(bytes) => {
            let head = Head { kind: 17, count: Some(count(bytes.len())?), many: true };
            placing(bytes, head)
        }
        Value::Shorts(words) => {
            let head = Head { kind: 18, count: Some(count(words.len())?), many: true };
            placing(words.iter().flat_map(|word| word.to_le_bytes()).collect(), head)
        }
        Value::Number(scalar, number) => {
            let [a, b, c, d, e, f, g, h] = number.to_le_bytes();
            done(&mut state, laid(scalar.kind(), Words { first: u32::from_le_bytes([a, b, c, d]), second: u32::from_le_bytes([e, f, g, h]) }))
        }
        Value::Numbers(scalar, bytes) => {
            let width = usize::try_from(scalar.width()).map_err(|_| Halt::Broken(Broken::State("型の大きさ")))?;
            let head = Head { kind: scalar.kind(), count: Some(count(bytes.len().div_ceil(width.max(1)))?), many: true };
            placing(bytes, head)
        }
        Value::Texts(texts) => strung((out, state.word), texts, Vec::new()),
        Value::Block(_) => Err(Halt::Broken(Broken::State("塊の値が値として見つかった"))),
    }
}

/// 文字列の並びの次のブロックを頼む。全部置けば、番地の並びを頼んで PROPVARIANT を書く。
pub(super) fn strung((out, word): (Va, Word), mut texts: Vec<Vec<u8>>, placed: Vec<u32>) -> Result<Step<Wanted, Next>, Halt> {
    if texts.is_empty() {
        let many = Some(count(placed.len())?);
        let pointers = placed.iter().flat_map(|address| word.address(*address)).collect();
        return Ok(Step::Ask(Wanted::Place(pointers), Next::Placed { out, head: Head { kind: 30, count: many, many: true } }));
    }
    let text = texts.remove(0);
    Ok(Step::Ask(Wanted::Place([text.as_slice(), &[0]].concat()), Next::Text { out, left: texts, placed }))
}
