use proptest::prelude::*;

use super::tables::{Layout, S3, S5, S7, S9, S15, S65535, single};
use super::{Audio, Channels, Header, read_bands, read_samples, sound_end};
use crate::Broken;
use crate::bits::Bits;
use crate::bits::tests::pack;
use crate::system::{Payload, Ticks};

/// 誤り検査の無い層 II のヘッダ。`mode` はチャンネルの組み方 2 ビットとその続き 2 ビット。
fn head(bit_rate: u8, rate: u8, padding: u8, mode: &str) -> String {
    format!("111111111111 1 10 1 {bit_rate:04b} {rate:02b} {padding} 0 {mode} 0000")
}

fn header(text: &str) -> Result<Header, Broken> {
    Header::read(&mut Bits::new(&pack(text)))
}

/// 表 3-B.2 の選び方は、1 チャンネル当たりのビットレートと標本の速さで決まる。大きさは 144 × ビットレート / 速さ。
#[test]
fn headers_choose_the_table_of_their_rate() -> Result<(), Broken> {
    let cases: [(u8, u8, &str, Layout, usize); 12] = [
        // 1 チャンネル: 48 kbit/s まで C、32 kHz なら D。
        (2, 0, "1100", Layout::C, 156),
        (2, 1, "1100", Layout::C, 144),
        (2, 2, "1100", Layout::D, 216),
        // 80 kbit/s まで A、それより上は 48 kHz だけ A でほかは B。
        (3, 0, "1100", Layout::A, 182),
        (5, 2, "1100", Layout::A, 360),
        (6, 0, "1100", Layout::B, 313),
        (6, 1, "1100", Layout::A, 288),
        (6, 2, "1100", Layout::B, 432),
        // 二つのチャンネルは半分ずつ。
        (6, 0, "0000", Layout::C, 313),
        (6, 2, "0000", Layout::D, 432),
        (9, 0, "0000", Layout::A, 522),
        (10, 0, "0000", Layout::B, 626),
    ];
    for (bit_rate, rate, mode, layout, size) in cases {
        for padding in 0..=1 {
            let read = header(&head(bit_rate, rate, padding, mode))?;
            assert_eq!((read.layout, read.size), (layout, size + usize::from(padding)), "{bit_rate} {rate} {mode}");
        }
    }
    // 上の副帯域を共にする組み方は、続きの 2 ビットが別々の副帯域の数 (4・8・12・16) を決める。ほかの組み方では見ない。
    for (mode, channels, separate) in [("0100", Channels::Two, 4), ("0101", Channels::Two, 8), ("0110", Channels::Two, 12), ("0111", Channels::Two, 16), ("0011", Channels::Two, 32), ("1011", Channels::Two, 32), ("1101", Channels::One, 32)] {
        let read = header(&head(8, 0, 0, mode))?;
        assert_eq!((read.channels, read.separate), (channels, separate), "{mode}");
    }
    for (bit_rate, rate) in [(0, 0), (15, 0), (8, 3)] {
        assert_eq!(header(&head(bit_rate, rate, 0, "0000")), Err(Broken::Header), "{bit_rate} {rate}");
    }
    Ok(())
}

/// 二つ目のチャンネルの割り当てと標本は、別々の副帯域の分だけ読む。
#[test]
fn only_separate_bands_are_read_twice() -> Result<(), Broken> {
    let read = |head: &str, allocations: &str, scales: usize, samples: &str| {
        let header = header(head)?;
        // 倍率は「三つとも同じ」(10) と符号 0 (1 段は 65536 / 3 * 2)。
        let data = pack(&format!("{allocations} {} {} {}", "10".repeat(scales), "000000".repeat(scales), samples.repeat(12)));
        let mut bits = Bits::new(&data);
        let bands = read_bands(&mut bits, &header)?;
        let [left, right] = read_samples(&mut bits, &header, &bands)?;
        // 残りはバイトに揃えた 0 だけ。
        assert!(bits.left() < 8, "{} ビット余る", bits.left());
        let signs = |times: Vec<[f32; 32]>| {
            assert!(times.iter().all(|time| Some(time) == times.first()));
            times.first().into_iter().flatten().map(|value| if *value > 0.0 { '+' } else if *value < 0.0 { '-' } else { '0' }).collect::<String>()
        };
        Ok::<_, Broken>((signs(left), signs(right)))
    };
    // 3 段の三つ組の符号: 0 は全て負、26 は全て正。
    let (minus, plus) = ("00000", "11010");
    let bands = |text: &str| format!("{text:0<32}");
    // 1 チャンネル、表 C (割り当ては 4・4・3×6 ビット): 二つ目の副帯域だけ。
    assert_eq!(read(&head(2, 0, 0, "1100"), "0000 0001 000 000 000 000 000 000", 1, plus)?, (bands("0+"), bands("")));
    // 四つまで別々: 四つ目は右だけ、五つ目は一つの符号を二つのチャンネルが違う倍率で使う。
    let allocations = "0000 0000 0000 0000 000 000 000 001 001 000 000 000";
    assert_eq!(read(&head(6, 0, 0, "0100"), allocations, 3, &format!("{minus}{plus}"))?, (bands("0000+"), bands("000-+")));
    Ok(())
}

/// 音の無いフレームの、読んでいない長さと足りない続き。
#[test]
fn unread_counts_down_by_whole_frames() -> Result<(), Broken> {
    let mut frame = pack(&head(2, 1, 0, "1100"));
    frame.resize(144, 0);
    let mut audio = Audio::open([frame.as_slice(), &frame, &[0; 5]].concat())?;
    assert_eq!(audio.unread(), 293);
    for left in [149, 5] {
        assert_eq!(audio.next_frame()?, Some(vec![0; 1152]));
        assert_eq!(audio.unread(), left);
    }
    // ヘッダに足りない 5 バイトは続きを待ち、6 バイト揃えば読む。
    assert_eq!(audio.next_frame(), Ok(None));
    audio.feed(&[0]);
    assert_eq!((audio.unread(), audio.next_frame()), (6, Err(Broken::Header)));
    Ok(())
}

/// 全ての量子化と倍率で、1 段の大きさは 65536 / 段の数 * 2^(1 - 符号/3)。丸めは表の小数 9 桁と単精度の仮数の分だけ。
#[test]
fn scales_fall_by_a_third_of_a_power() {
    let fine = (4..=16).map(|bits| single(u16::MAX >> (16 - bits), bits));
    for steps in [S3, S5, S7, S9].into_iter().chain(fine) {
        for code in 0_u8..63 {
            let exact = libm::exp2(1.0 - f64::from(code) / 3.0) * 65_536.0 / f64::from(steps.levels);
            let cover = f64::from(u32::from(steps.levels).next_power_of_two());
            let unit = f64::from(steps.unit(u32::from(code)));
            assert!((unit - exact).abs() <= 0.5e-9 * 65_536.0 / cover + exact * libm::exp2(-24.0), "{steps:?} の {code}: {unit} と {exact}");
        }
        assert_eq!(steps.unit(63).to_bits(), 0);
    }
    assert!((S15.centred(0) + 7.0).abs() < f32::EPSILON && (S65535.centred(65_534) - 32_767.0).abs() < f32::EPSILON);
}

/// 音の無い、標本の速さの番号 `rate` のフレーム (1 チャンネル、48 kbit/s)。
fn silent(rate: u8) -> Vec<u8> {
    let mut frame = pack(&head(2, rate, 0, "1100"));
    frame.resize([156, 144, 216][usize::from(rate)], 0);
    frame
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(64))]

    /// どこで区切って渡しても、読んでいない長さは、渡した長さから読んだフレームの長さを引いたもので、揃ったフレームは全て読める。
    #[test]
    fn unread_is_what_was_fed_and_not_decoded(rate in 0..3u8, frames in 1..5usize, extra in 0..4usize, sizes in prop::collection::vec(1..400usize, 1..5)) {
        let frame = silent(rate);
        let stream = [frame.repeat(frames), vec![0; extra]].concat();
        let (first, mut rest) = stream.split_at(6);
        let mut audio = Audio::open(first.to_vec()).unwrap();
        let (mut fed, mut read) = (first.len(), 0_usize);
        for size in sizes.iter().cycle() {
            while let Some(samples) = audio.next_frame().unwrap() {
                prop_assert_eq!(samples, vec![0; 1152]);
                read = read.saturating_add(frame.len());
            }
            prop_assert!(read <= fed && fed < read.saturating_add(frame.len()));
            prop_assert_eq!(audio.unread(), fed.saturating_sub(read));
            if rest.is_empty() {
                break;
            }
            let (piece, after) = rest.split_at(rest.len().min(*size));
            audio.feed(piece);
            prop_assert_eq!(audio.unread(), fed.saturating_sub(read).saturating_add(piece.len()));
            fed = fed.saturating_add(piece.len());
            rest = after;
        }
    }

    /// 音の終わりは、最後の時刻のある組で始まる最初のフレームから、揃ったフレームの標本の数だけ後。前の組の残りは読み飛ばす。
    #[test]
    fn the_end_counts_the_frames_after_the_last_time(rate in 0..3u8, start in 0..1u64 << 33, before in 0..100usize, frames in 0..40usize, cut in 0..140usize, at in 0..6_000usize) {
        let frame = silent(rate);
        // 最後のフレームは途中で切れている。
        let data = [vec![0; before], frame.repeat(frames), frame[..cut].to_vec()].concat();
        // 時刻のある組に、最初のフレームの頭が入る。
        let (first, second) = data.split_at(at.clamp(before.saturating_add(1).min(data.len()), data.len()));
        let time = |count| Ticks::default().after(count);
        let payloads = [
            Payload { start: time(7), data: frame.clone() }, Payload { start: time(start), data: first.to_vec() }, Payload { start: None, data: second.to_vec() },
        ];
        let hertz = [44_100, 48_000, 32_000][usize::from(rate)];
        let length = u64::try_from(frames).unwrap().saturating_mul(1152 * 90_000).checked_div(hertz).unwrap();
        let expected = if frames == 0 { None } else { Some(start.saturating_add(length)) };
        prop_assert_eq!(sound_end(&payloads).map(Ticks::count), expected);
    }
}
