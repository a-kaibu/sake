//! 源の行を読む順の試験: 高さ 19 の源への Windows の要求の記録 (guest/wicorder.golden) と比べる。

use super::Held;
use crate::{Format, Interpolation, Rect, Scaler, Shrink, Size};

/// 記録の源の大きさ。
const WHOLE: Size = Size { width: 13, height: 19 };

/// `,` で区切った四つの数の矩形。
fn rect(text: &str) -> Rect {
    let [x, y, width, height]: [u32; 4] = text.split(',').map(|word| word.parse().unwrap()).collect::<Vec<_>>().try_into().unwrap();
    Rect { x, y, size: Size { width, height } }
}

/// ゲストの源の行 `read` の画素。
fn painted(read: &Rect) -> Vec<u8> {
    (read.x..).zip(0..read.size.width).map(|(x, _)| u8::try_from(x.wrapping_mul(7).wrapping_add(read.y.wrapping_mul(13)) & 0xff).unwrap()).collect()
}

/// 1 行を 256 バイトに置き、残りを 0xCC にした答えの、ゲストと同じ FNV-1a のハッシュ。
fn answer_hash(pixels: &[u8], size: Size) -> u32 {
    let width = usize::try_from(size.width).unwrap();
    pixels.chunks(width).flat_map(|row| row.iter().copied().chain(std::iter::repeat_n(0xcc, 256_usize.strict_sub(width)))).fold(0x811c_9dc5, |hash, byte| (hash ^ u32::from(byte)).wrapping_mul(0x0100_0193))
}

/// 補間・大きさ・縮める源の有無ごとに 22 回続けて写したときの、全ての要求と答えの画素が Windows と同じ (`unsettled` は Windows の答えが実行ごとに違う矩形)。
#[test]
fn rows_are_read_in_the_order_of_windows() {
    let golden = include_str!("../../../../../guest/wicorder.golden");
    let (mut blocks, mut unsettled) = (0, 0);
    for block in golden.split("scaler ").skip(1) {
        let mut lines = block.lines();
        let head: Vec<u32> = lines.next().unwrap().split([' ', ',']).map(|word| word.parse().unwrap()).collect();
        let [able, mode, width, height] = head[..] else { panic!("{head:?}") };
        let modes = [Interpolation::Nearest, Interpolation::Linear, Interpolation::Cubic, Interpolation::Fant, Interpolation::HighQualityCubic];
        let mode = modes[usize::try_from(mode).unwrap()];
        let target = Size { width, height };
        // 縮められる源は、高品質の三次でないときに縮めて読む。
        let source = if able == 1 && mode != Interpolation::HighQualityCubic { Shrink::closest(WHOLE, target).size(WHOLE) } else { WHOLE };
        let scaler = Scaler::new(mode, Format::Gray8, None, source, target).unwrap();
        let mut held = Held::default();
        for line in lines {
            let (shown, asked) = line.trim().split_once(':').unwrap();
            let mut reads: Vec<Rect> = Vec::new();
            for word in asked.split(' ') {
                if word.contains(',') {
                    reads.push(rect(word.trim_start_matches('t')));
                }
            }
            let shown = rect(shown);
            // 縮めた源が答えと同じ大きさなら、計算をせずに源へそのまま渡す (guest/wicshrink.golden)。
            if able == 1 && source == target {
                assert_eq!(reads, [shown], "{head:?} {line}");
                continue;
            }
            let part = scaler.part(shown, &held).unwrap();
            assert_eq!(part.reads(), reads, "{head:?} {line}");
            let read = part.reads().iter().map(painted).collect();
            let shown_pixels = part.pixels(&mut held, read);
            assert_eq!(shown_pixels.len(), usize::try_from(shown.size.width * shown.size.height).unwrap());
            match asked.rsplit_once(' ').unwrap().1 {
                "unsettled" => unsettled += 1,
                hash => assert_eq!(format!("0x{:08x}", answer_hash(&shown_pixels, shown.size)), hash, "{head:?} {line}"),
            }
        }
        blocks += 1;
    }
    assert_eq!((blocks, unsettled), (180, 16));
}

/// 残る行は前の画素のままで、読んだ行だけが新しい。
#[test]
fn kept_rows_show_the_old_pixels() {
    let size = Size { width: 1, height: 9 };
    let scaler = Scaler::new(Interpolation::HighQualityCubic, Format::Gray8, None, size, size).unwrap();
    let mut held = Held::default();
    let mut copied = |y: u32, value: u8| {
        let part = scaler.part(Rect { x: 0, y, size: Size { width: 1, height: 1 } }, &held).unwrap();
        let read = vec![vec![value]; part.reads().len()];
        part.pixels(&mut held, read)
    };
    assert_eq!(copied(4, 10), [10]);
    // 同じ行は一つも読まない。
    assert_eq!(copied(4, 200), [10]);
    // 次の行は、終わりの一行だけを読む。中心の行は前のまま。
    assert_eq!(copied(5, 200), [10]);
    // 上へ戻れば全て読む。
    assert_eq!(copied(4, 200), [200]);
}
