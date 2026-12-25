//! コマンドの列を値から組み立てて読み、元の値になることを確かめる。

use proptest::prelude::*;

use super::{Command, Start, main, split, start};
use crate::{Fault, Registers};

/// 組み立てるコマンドと、読んだ結果。
#[derive(Clone, Debug)]
struct Built {
    id: u32,
    body: Vec<u8>,
    /// 拒むなら、その理由。
    refused: Option<Fault>,
}

impl Built {
    fn expected(&self) -> Command<'_> {
        match self.id {
            0x19 => Command::Segment(&self.body),
            0x5 => Command::Thread(&self.body),
            0x24 | 0x25 | 0x2F | 0x30 | 0x32 => Command::Version,
            0xE => Command::Linker,
            0x8000_0028 => Command::Main(&self.body),
            _ => Command::Other,
        }
    }
}

/// 番号と大きさを付けた列。
fn encode(commands: &[Built]) -> Vec<u8> {
    let mut bytes = Vec::new();
    for command in commands {
        bytes.extend_from_slice(&command.id.to_le_bytes());
        bytes.extend_from_slice(&u32::try_from(command.body.len().saturating_add(8)).unwrap().to_le_bytes());
        bytes.extend_from_slice(&command.body);
    }
    bytes
}

/// `words` を先頭から並べ、`length` バイトまで 0 で埋める。
fn words(words: &[u32], length: usize) -> Vec<u8> {
    let mut bytes: Vec<u8> = words.iter().flat_map(|word| word.to_le_bytes()).collect();
    bytes.resize(length, 0);
    bytes
}

fn built(id: u32, body: Vec<u8>, refused: Option<Fault>) -> Built {
    Built { id, body, refused }
}

/// 種類ごとのコマンド。中身が足りない・拒むものも含む。
fn command() -> impl Strategy<Value = Built> {
    let any_body = || prop::collection::vec(any::<u8>(), 0..24);
    // (中身が足りないと拒むコマンドと、その足りる長さ)
    let sized = prop_oneof![Just((0x1B_u32, 16_usize)), Just((0x24, 8)), Just((0x25, 8)), Just((0x2F, 8)), Just((0x30, 8))];
    let platform = prop_oneof![Just(1_u32), Just(2), Just(10), Just(6), any::<u32>()];
    let cipher = prop_oneof![Just(0_u32), Just(1), any::<u32>()];
    let name = prop_oneof![Just(&b"/usr/lib/dyld\0"[..]), Just(&b"/usr/lib/dyld"[..]), Just(&b"/usr/lib/dylb\0"[..])];
    prop_oneof![
        any_body().prop_map(|body| built(0x19, body, None)),
        any_body().prop_map(|body| built(0x5, body, None)),
        any_body().prop_map(|body| built(0x1, body, Some(Fault::Segment))),
        any_body().prop_map(|body| {
            let refused = (body.len() < 16).then_some(Fault::Commands);
            built(0x8000_0028, body, refused)
        }),
        (prop_oneof![Just(0x2_u32), Just(0xB), Just(0x1D)], any_body()).prop_map(|(id, body)| built(id, body, None)),
        (sized, 0_usize..24).prop_map(|((id, least), length)| built(id, vec![0; length], (length < least).then_some(Fault::Commands))),
        (platform, 0_usize..24).prop_map(|(platform, length)| {
            let refused = if length < 16 { Some(Fault::Commands) } else { [2, 10].contains(&platform).then_some(Fault::Platform) };
            let mut body = words(&[platform], length.max(4));
            body.truncate(length);
            built(0x32, body, refused)
        }),
        (prop_oneof![Just(0x21_u32), Just(0x2C)], cipher, 0_usize..24).prop_map(|(id, cipher, length)| {
            let refused = if length < 12 { Some(Fault::Commands) } else { (cipher != 0).then_some(Fault::Encrypted) };
            let mut body = words(&[7, 8, cipher], length.max(12));
            body.truncate(length);
            built(id, body, refused)
        }),
        (name, 0_usize..6).prop_map(|(name, padding)| {
            // (名前の位置は、番号と大きさも数える)
            let at = 4_usize.saturating_add(padding);
            let mut body = words(&[u32::try_from(at.saturating_add(8)).unwrap()], at);
            body.extend_from_slice(name);
            built(0xE, body, (!name.ends_with(b"dyld\0")).then_some(Fault::Linker))
        }),
    ]
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(500))]

    /// 全て読めるか、初めに拒むコマンドの理由で止まる。後ろの余りは読まない。
    #[test]
    fn commands_read_back_as_built(commands in prop::collection::vec(command(), 0..6), rest in prop::collection::vec(any::<u8>(), 0..12)) {
        let mut bytes = encode(&commands);
        bytes.extend_from_slice(&rest);
        let read = split(&bytes, u32::try_from(commands.len()).unwrap());
        if let Some(fault) = commands.iter().find_map(|command| command.refused) {
            prop_assert_eq!(read, Err(fault));
        } else {
            prop_assert_eq!(read, Ok(commands.iter().map(Built::expected).collect::<Vec<_>>()));
        }
    }

    /// 数が多いか列が途中で切れれば、そこまでのどれも拒まない限り `Commands`。
    #[test]
    fn a_short_list_is_refused(commands in prop::collection::vec(command(), 0..4), cut in 1_usize..40) {
        let mut commands: Vec<Built> = commands.into_iter().filter(|command| command.refused.is_none()).collect();
        commands.push(built(0x2, Vec::new(), None));
        let count = u32::try_from(commands.len()).unwrap();
        let mut bytes = encode(&commands);
        prop_assert_eq!(split(&bytes, count.saturating_add(1)), Err(Fault::Commands));
        bytes.truncate(bytes.len().saturating_sub(cut));
        prop_assert_eq!(split(&bytes, count), Err(Fault::Commands));
    }

    /// 大きさが番号と大きさの欄より小さいコマンドは拒む。
    #[test]
    fn a_size_under_the_header_is_refused(size in 0_u32..8) {
        let bytes = words(&[2, size], 16);
        prop_assert_eq!(split(&bytes, 1), Err(Fault::Commands));
    }

    /// 状態を幾つ並べても、最後のものの入口とレジスタで始まる。一つでも種類か長さが違うか、途中で切れれば拒む。
    #[test]
    fn the_last_thread_state_wins(states in prop::collection::vec(state(), 1..4), wrong in 0_usize..4, which in 0_usize..2, cut in 1_usize..100) {
        let mut body: Vec<u8> = states.iter().flat_map(|state| thread(4, 42, state)).collect();
        prop_assert_eq!(start(&body), Ok(expected(states.last().unwrap())));
        // (状態の切れ目で切れば、その手前の状態が最後になる)
        let kept = body.len().saturating_sub(cut);
        let read = match kept.checked_div(176).filter(|_| kept % 176 == 0).and_then(|whole| states.get(whole.checked_sub(1)?)) {
            Some(state) => Ok(expected(state)),
            None => Err(Fault::Start),
        };
        prop_assert_eq!(start(&body[..kept]), read);
        if wrong < states.len() {
            let at = wrong.saturating_mul(176).saturating_add(which.saturating_mul(4));
            body[at] ^= 1;
            prop_assert_eq!(start(&body), Err(Fault::Start));
        }
    }
}

/// 状態の始まり。
fn expected(state: &[u64; 21]) -> Start {
    let (general, rest) = state.split_first_chunk::<16>().unwrap();
    Start { entry: rest[0], registers: Registers { general: *general, flags: rest[1] } }
}

/// rax から rip・rflags・cs・fs・gs までの 21 個。
fn state() -> impl Strategy<Value = [u64; 21]> {
    prop::array::uniform21(any::<u64>())
}

/// 種類と 32 ビットで数えた長さを付けた状態。
fn thread(flavor: u32, count: u32, state: &[u64; 21]) -> Vec<u8> {
    let mut bytes = words(&[flavor, count], 8);
    bytes.extend(state.iter().flat_map(|value| value.to_le_bytes()));
    bytes
}

/// 中身の足りる長さは、番号ごとにちょうどこの数。
#[test]
fn a_body_must_be_long_enough() {
    for (id, least) in [(0x1B, 16), (0x24, 8), (0x25, 8), (0x2F, 8), (0x30, 8), (0x32, 16), (0x21, 12), (0x2C, 12)] {
        for (length, read) in [(least - 1, false), (least, true)] {
            let bytes = encode(&[built(id, vec![0; length], None)]);
            assert_eq!(split(&bytes, 1).is_ok(), read, "{id:#x} {length}");
        }
    }
}

#[test]
fn a_thread_command_needs_a_state() {
    assert_eq!(start(&[]), Err(Fault::Start));
}

#[test]
fn a_main_command_names_its_entry() {
    let body = words(&[0x530, 0, 0x2000, 1], 16);
    assert_eq!(main(&body), Ok((0x530, 0x1_0000_2000)));
    assert_eq!(main(&body[..15]), Err(Fault::Commands));
}
