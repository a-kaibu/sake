use super::*;
use crate::Shrink;

/// Windows がゲームの流れを読んだのと同じに、4096 バイトずつ足しながら一行ずつ進め、読み足した行を返す。
fn read_at(data: &[u8], height: u32) -> Vec<u32> {
    let mut consumed = Consumed::default();
    let mut have = data.len().min(4096);
    let mut reads = Vec::new();
    for row in 0..height {
        while consumed.advance(data.get(..have).unwrap_or(data), false, row.saturating_add(1), Shrink::Whole) == Reached::More {
            reads.push(row);
            have = have.saturating_add(4096).min(data.len());
        }
        assert!(consumed.ready(data.get(..have).unwrap_or(data), Shrink::Whole) > row);
    }
    reads
}

/// 期待する行は Windows 実機の読みの行。
#[test]
fn rows_need_more_of_the_file_as_they_go_down() {
    assert_eq!(read_at(include_bytes!("data/big.jpg"), 96), [16, 32, 56, 80]);
    assert_eq!(read_at(include_bytes!("data/big420.jpg"), 96), [30, 62]);
}

/// 4:2:2 は前後の行を見ないので、解読した MCU の行 (8 行) は全て数える。実機の次の読みは 64 行目より下の写しで起きた。
#[test]
fn horizontally_halved_colours_need_no_rows_below() {
    let data = include_bytes!("data/big422.jpg");
    assert!(matches!(read_at(data, 96).as_slice(), &[row] if row >= 64));
    let mut consumed = Consumed::default();
    assert_eq!(consumed.advance(data, true, 9, Shrink::Whole), Reached::Ready);
    assert_eq!(consumed.ready(data, Shrink::Whole), 16);
}

#[test]
fn a_shrunk_decode_needs_no_rows_below() {
    let data = include_bytes!("data/big420.jpg");
    let (mut whole, mut shrunk) = (Consumed::default(), Consumed::default());
    assert_eq!((whole.advance(data, true, 32, Shrink::Whole), shrunk.advance(data, true, 32, Shrink::Half)), (Reached::Ready, Reached::Ready));
    // 元の大きさは下の MCU の行まで読み、下の 2 行を数えない。縮めた解読は要る MCU の行だけ。
    assert_eq!((whole.ready(data, Shrink::Whole), shrunk.ready(data, Shrink::Half)), (46, 32));
}

#[test]
fn restart_markers_are_passed() {
    assert_eq!(read_at(include_bytes!("data/restart.jpg"), 96), [16, 32, 56, 80]);
}

#[test]
fn a_cut_head_needs_more() {
    let data = include_bytes!("data/big.jpg");
    assert_eq!(Consumed::headed(&data[..100]), Reached::More);
    assert_eq!(Consumed::headed(&data[..4096]), Reached::Ready);
    assert_eq!(Consumed::default().ready(&data[..100], Shrink::Whole), 0);
}

#[test]
fn other_shapes_are_not_measured() {
    let data = include_bytes!("data/bigprog.jpg");
    assert_eq!(Consumed::default().advance(data, false, 1, Shrink::Whole), Reached::Unmeasured);
}

#[test]
fn a_cut_file_has_all_of_its_rows() {
    let data = include_bytes!("data/big.jpg");
    assert_eq!(Consumed::default().advance(&data[..12664], true, 96, Shrink::Whole), Reached::Ready);
    // 流れの終わりでなければ続きが要る。
    assert_eq!(Consumed::default().advance(&data[..12664], false, 96, Shrink::Whole), Reached::More);
    // 絵の終わりの印が無いだけのファイルは、全部の行を解読できる。
    assert_eq!(Consumed::default().advance(&data[..data.len() - 2], true, 96, Shrink::Whole), Reached::Ready);
}

#[test]
fn an_ended_file_that_is_short_of_bits_is_not_measured() {
    let mut data = include_bytes!("data/big.jpg")[..12664].to_vec();
    data.extend_from_slice(&[0xff, 0xd9]);
    assert_eq!(Consumed::default().advance(&data, true, 96, Shrink::Whole), Reached::Unmeasured);
}

proptest::proptest! {
    /// 少しずつ足して進めても、全部を一度に渡したのと同じ所に着く。壊れた中身でも止まらない。
    #[test]
    fn growing_the_file_reaches_the_same_place(at in 600_usize..4000, byte: u8, step in 1_usize..3000, rows in 1_u32..97) {
        let mut data = include_bytes!("data/restart.jpg").to_vec();
        if let Some(to) = data.get_mut(at) {
            *to = byte;
        }
        let mut whole = Consumed::default();
        let expected = whole.advance(&data, false, rows, Shrink::Whole);
        let mut grown = Consumed::default();
        let mut have = 0;
        let mut reached = Reached::More;
        while reached == Reached::More && have < data.len() {
            have = have.saturating_add(step).min(data.len());
            reached = grown.advance(data.get(..have).unwrap_or(&data), false, rows, Shrink::Whole);
        }
        proptest::prop_assert_eq!(reached, expected);
        if expected == Reached::Ready {
            proptest::prop_assert_eq!(grown, whole);
        }
    }
}

proptest::proptest! {
    /// 見出しは長く読むほど届いたままで、解読できたと言う行は解読できる数に入る。
    #[test]
    fn longer_reads_keep_the_head(short in 0_usize..5000, more in 0_usize..5000, rows in 1_u32..97) {
        let data = include_bytes!("data/restart.jpg");
        let (short, long) = (short.min(data.len()), short.saturating_add(more).min(data.len()));
        if Consumed::headed(&data[..short]) == Reached::Ready {
            proptest::prop_assert_eq!(Consumed::headed(&data[..long]), Reached::Ready);
        }
        let mut consumed = Consumed::default();
        if consumed.advance(&data[..long], false, rows, Shrink::Whole) == Reached::Ready {
            proptest::prop_assert!(consumed.ready(&data[..long], Shrink::Whole) >= rows.min(80));
        }
        proptest::prop_assert!(consumed.ready(&data[..long], Shrink::Whole) <= 80);
    }
}
