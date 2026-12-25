//! 標準 MIDI ファイル (SMF) の中身から決まる、フィルタグラフの答え: 読めるかと、最後の出来事の時刻。
//!
//! 規則は Windows 実機 (docs/measured/quartz.md)。終わりの時刻は、トラックの終わりの印を除く最後の出来事 (音・制御・文字など種類に
//! よらない) の時刻で、印までの空きは数えない。音の合成はホストの仕事なので、ここは音符の中身を見ない。

use kome::Duration;

use crate::win::cases::QuartzCase;

#[cfg(kani)]
mod proofs;

/// 音楽として読めない理由。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Unread {
    /// 空のファイル (種類が分からない)。
    Empty,
    /// MIDI の見出しはあるが、中身が壊れている。
    Broken,
    /// Windows の答えを測っていない形。
    Unmeasured(QuartzCase),
}

/// テンポの出来事の無いうちの、四分音符のマイクロ秒。
const DEFAULT_TEMPO: u32 = 500_000;

/// 一つの刻み (tick) の長さの決まり方 (見出しの division)。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Division {
    /// 四分音符を分ける数 (1 以上)。長さはテンポで変わる。
    Quarter(u32),
    /// 一秒の刻みの数 (1 以上、SMPTE の時刻)。テンポでは変わらない。
    Second(u32),
}

impl Division {
    /// 見出しの division の欄 `raw`。
    ///
    /// # 契約
    /// - 拒む: 0 の分け方と、20・24・25・29・30 でない枚数の SMPTE の時刻は `Unmeasured`
    /// - 後: 上のビットが 0 なら四分音符を分ける数、1 なら一秒の枚数 (29 は 30 と同じ) と一枚の刻みの積 @kani(midi_division_reads_every_word) @test(lengths_follow_the_measured_rules)
    ///
    /// 篩型で絞らない: 欄はファイルの値で、u16 の全ての値をとる
    #[flux_rs::spec(fn(u16) -> Result<Division, Unread>)]
    fn of(raw: u16) -> Result<Division, Unread> {
        let [high, low] = raw.to_be_bytes();
        if raw == 0 {
            return Err(Unread::Unmeasured(QuartzCase::MidiDivision));
        }
        if high < 0x80 {
            return Ok(Division::Quarter(u32::from(raw)));
        }
        let frames = match high.wrapping_neg() {
            29 => 30,
            frames @ (20 | 24 | 25 | 30) => u32::from(frames),
            _ => return Err(Unread::Unmeasured(QuartzCase::MidiDivision)),
        };
        if low == 0 {
            return Err(Unread::Unmeasured(QuartzCase::MidiDivision));
        }
        Ok(Division::Second(frames.wrapping_mul(u32::from(low))))
    }
}

/// 頭から順に読むバイト列。
struct Cursor<'a> {
    /// まだ読んでいないバイト。
    rest: &'a [u8],
}

impl<'a> Cursor<'a> {
    /// 次の `len` バイト。
    ///
    /// # 契約
    /// - 拒む: 残りが足りなければ `Broken` で動かない
    /// - 後: 次の `len` バイトを返し、その後ろへ進む @test(broken_files_are_refused)
    /// - 変える: self
    /// - 失敗: 何も変えない
    ///
    /// 篩型で絞らない: 長さはどの値でも (残りの長さと比べるだけ)
    #[flux_rs::spec(fn(&mut Self, usize) -> Result<&[u8], Unread>)]
    fn take(&mut self, len: usize) -> Result<&'a [u8], Unread> {
        let (taken, rest) = self.rest.split_at_checked(len).ok_or(Unread::Broken)?;
        self.rest = rest;
        Ok(taken)
    }

    /// 次の `N` バイト。
    ///
    /// # 契約
    /// - 拒む: 残りが足りなければ `Broken` で動かない
    /// - 後: 次の `N` バイトを返し、その後ろへ進む @test(broken_files_are_refused)
    /// - 変える: self
    /// - 失敗: 何も変えない
    ///
    /// 篩型で絞らない: 長さはどの値でも (残りの長さと比べるだけ)
    #[flux_rs::spec(fn(&mut Self) -> Result<[u8; _], Unread>)]
    fn array<const N: usize>(&mut self) -> Result<[u8; N], Unread> {
        self.take(N)?.try_into().map_err(|_| Unread::Broken)
    }

    /// 可変長の数 (7 ビットずつ、最大 4 バイト)。
    ///
    /// # 契約
    /// - 拒む: 途中で終わるか、4 バイトで終わらなければ `Broken`
    /// - 後: 上の桁から 7 ビットずつ並べた数 @kani(midi_variable_numbers) @test(broken_files_are_refused)
    /// - 変える: self
    /// - 失敗: 変えうる self — 読めた所まで進む
    ///
    /// 篩型で絞らない: 数はどの値でも (ファイルの値を読むだけ)
    #[flux_rs::spec(fn(&mut Self) -> Result<u32, Unread>)]
    fn number(&mut self) -> Result<u32, Unread> {
        let mut value = 0_u32;
        for _ in 0..4 {
            let [byte] = self.array()?;
            value = value.wrapping_mul(0x80) | u32::from(byte & 0x7F);
            if byte < 0x80 {
                return Ok(value);
            }
        }
        Err(Unread::Broken)
    }

    /// 長さの付いた区画 (名前 4 バイト、長さ 4 バイト、中身)。
    ///
    /// # 契約
    /// - 拒む: 名前が `name` でないか、中身が長さに足りなければ `Broken`
    /// - 後: 中身を返し、その後ろへ進む @test(broken_files_are_refused)
    /// - 変える: self
    /// - 失敗: 変えうる self — 見出しの後ろまで進む
    ///
    /// 篩型で絞らない: 名前はどの値でも (比べるだけ)
    #[flux_rs::spec(fn(&mut Self, [u8; 4]) -> Result<Cursor, Unread>)]
    fn chunk(&mut self, name: [u8; 4]) -> Result<Cursor<'a>, Unread> {
        if self.array()? != name {
            return Err(Unread::Broken);
        }
        let len = usize::try_from(u32::from_be_bytes(self.array()?)).map_err(|_| Unread::Broken)?;
        Ok(Cursor { rest: self.take(len)? })
    }
}

/// テンポの替わる所。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Change {
    /// 頭からの刻み。
    tick: u64,
    /// ここからの四分音符のマイクロ秒。
    tempo: u32,
}

/// トラックを読んだもの。
#[derive(Debug, Default)]
struct Tracks {
    /// 終わりの印を除く最後の出来事の刻み。
    last: u64,
    /// テンポの替わる所 (読んだ順)。
    changes: Vec<Change>,
}

impl Tracks {
    /// 一つのトラックを終わりの印まで読む。
    ///
    /// # 契約
    /// - 拒む: 終わりの印が無い、状態の無いデータ、SMF に無い状態のバイト、3 バイトでないテンポなら `Broken` @test(broken_files_are_refused)
    /// - 後: `last` は前の値とこのトラックの最後の出来事の遅い方。テンポの替わる所を足す @test(lengths_follow_the_measured_rules)
    /// - 変える: self
    /// - 失敗: 変えうる self — 読めた所まで進む
    fn read(&mut self, mut track: Cursor<'_>) -> Result<(), Unread> {
        let mut tick = 0_u64;
        let mut running = None;
        loop {
            tick = tick.saturating_add(u64::from(track.number()?));
            let [first] = track.array()?;
            match first {
                0xFF => {
                    let [kind] = track.array()?;
                    let len = track.number()?;
                    let body = track.take(usize::try_from(len).map_err(|_| Unread::Broken)?)?;
                    match (kind, body) {
                        (0x2F, _) => return Ok(()),
                        (0x51, &[a, b, c]) => self.changes.push(Change { tick, tempo: u32::from_be_bytes([0, a, b, c]) }),
                        (0x51, _) => return Err(Unread::Broken),
                        _ => {}
                    }
                }
                0xF0 | 0xF7 => {
                    let len = track.number()?;
                    track.take(usize::try_from(len).map_err(|_| Unread::Broken)?)?;
                }
                0x80..=0xEF => {
                    track.take(data_len(first))?;
                    running = Some(first);
                }
                0x00..=0x7F => {
                    let status = running.ok_or(Unread::Broken)?;
                    track.take(data_len(status).saturating_sub(1))?;
                }
                0xF1..=0xF6 | 0xF8..=0xFE => return Err(Unread::Broken),
            }
            self.last = self.last.max(tick);
        }
    }

    /// 最後の出来事の時刻。
    ///
    /// # 契約
    /// - 拒む: ナノ秒の u64 に収まらなければ `Unmeasured`
    /// - 後: 刻みを、そこでのテンポの長さで足し合わせた時刻 (SMPTE の時刻ならテンポによらない) @test(lengths_follow_the_measured_rules) @test(tempo_changes_add_up)
    fn length(mut self, division: Division) -> Result<Duration, Unread> {
        let over = Unread::Unmeasured(QuartzCase::MidiTooLong);
        let nanos = match division {
            Division::Second(rate) => self.last.checked_mul(1_000_000_000).ok_or(over)?.checked_div(u64::from(rate)).ok_or(over)?,
            Division::Quarter(parts) => {
                // 同じ刻みでは後で読んだものが残る。
                self.changes.sort_by_key(|change| change.tick);
                let mut at = Change { tick: 0, tempo: DEFAULT_TEMPO };
                let mut micros = 0_u64;
                for next in self.changes.into_iter().chain([Change { tick: self.last, tempo: 0 }]) {
                    let span = next.tick.saturating_sub(at.tick).checked_mul(u64::from(at.tempo)).ok_or(over)?;
                    micros = micros.checked_add(span).ok_or(over)?;
                    at = next;
                }
                micros.checked_mul(1000).ok_or(over)?.checked_div(u64::from(parts)).ok_or(over)?
            }
        };
        Ok(Duration::from_nanos(nanos))
    }
}

/// 中身 `file` の音楽の、最後の出来事の時刻。
///
/// # 契約
/// - 拒む: 空なら `Empty`、壊れた SMF なら `Broken`、SMF でも RMID の RIFF でもない中身と測っていない形は `Unmeasured`
/// - 後: 見出しの数だけトラックを同じ頭から並べて鳴らしたときの、最後の出来事の時刻 (形式の番号によらない。数を超えるトラックは読まない) @test(lengths_follow_the_measured_rules) @test(tempo_changes_add_up)
///
/// 篩型で絞らない: 切れ端はどの長さでも (長さは中で確かめる)
#[flux_rs::spec(fn(&[u8]) -> Result<Duration, Unread>)]
pub(super) fn length(file: &[u8]) -> Result<Duration, Unread> {
    if file.is_empty() {
        return Err(Unread::Empty);
    }
    let wrapped = file.starts_with(b"RIFF") && file.get(8..16) == Some(b"RMIDdata".as_slice());
    let rest = if wrapped { file.get(20..).unwrap_or(&[]) } else { file };
    if !rest.starts_with(b"MThd") {
        return Err(Unread::Unmeasured(QuartzCase::NotMidi));
    }
    let mut song = Cursor { rest };
    let mut head = song.chunk(*b"MThd")?;
    let _format: [u8; 2] = head.array()?;
    let count = u16::from_be_bytes(head.array()?);
    let division = Division::of(u16::from_be_bytes(head.array()?))?;
    let mut tracks = Tracks::default();
    for _ in 0..count {
        tracks.read(song.chunk(*b"MTrk")?)?;
    }
    tracks.length(division)
}

/// 状態のバイト `status` (0x80 から 0xEF) に続くデータのバイト数。
///
/// # 契約
/// - 後: プログラムの切り替えとチャンネルの圧力は 1、他は 2 @kani(midi_data_lengths)
#[flux_rs::spec(fn(u8) -> usize{v: v == 1 || v == 2})]
const fn data_len(status: u8) -> usize {
    match status {
        0xC0..=0xDF => 1,
        _ => 2,
    }
}

#[cfg(test)]
mod tests {
    use super::{Unread, length};
    use crate::win::cases::QuartzCase;

    /// 見出しと、中身を並べたトラック。
    fn song(format: u16, count: u16, division: u16, tracks: &[&[u8]]) -> Vec<u8> {
        let mut file = [b"MThd".as_slice(), &6_u32.to_be_bytes(), &format.to_be_bytes(), &count.to_be_bytes(), &division.to_be_bytes()].concat();
        for track in tracks {
            file.extend_from_slice(b"MTrk");
            file.extend_from_slice(&u32::try_from(track.len()).expect("短いトラック").to_be_bytes());
            file.extend_from_slice(track);
        }
        file
    }

    /// ミリ秒の長さ。
    fn millis(file: &[u8]) -> Result<u64, Unread> {
        length(file).map(|length| length.nanos() / 1_000_000)
    }

    /// 480 刻みの後の音量の制御。
    const HALF: &[u8] = &[0x83, 0x60, 0xB0, 7, 100];
    /// 終わりの印。
    const END: &[u8] = &[0, 0xFF, 0x2F, 0];

    /// Windows 実機で長さを読んだファイル (docs/measured/quartz.md) と同じ答えになる。
    #[test]
    fn lengths_follow_the_measured_rules() {
        let half = [HALF, END].concat();
        assert_eq!(millis(&song(0, 1, 480, &[&half])), Ok(500));
        // 終わりの印までの空きは数えない。
        assert_eq!(millis(&song(0, 1, 480, &[&[0x83, 0x60, 0xFF, 0x2F, 0]])), Ok(0));
        // 文字・専用の出来事も数える。
        for event in [[0xFF, 1, 2, b'h', b'i'].as_slice(), &[0xF0, 2, 0x7E, 0xF7], &[0xF7, 1, 0xF8], &[0xC0, 5], &[0xD0, 5], &[0xE0, 0, 64]] {
            assert_eq!(millis(&song(0, 1, 480, &[&[&[0x83, 0x60], event, END].concat()])), Ok(500), "{event:?}");
        }
        // 同じ状態を省いた続き (文字を挟んでも)、終わりの後の出来事。
        assert_eq!(millis(&song(0, 1, 480, &[&[HALF, &[0, 0xFF, 1, 0], &[0x83, 0x60, 7, 100], END, HALF].concat()])), Ok(1000));
        // どの形式の番号でも、見出しの数だけのトラックが同じ頭から並ぶ。
        let one = [HALF, HALF, END].concat();
        for format in 0..4 {
            assert_eq!(millis(&song(format, 2, 480, &[&half, &one])), Ok(1000));
            assert_eq!(millis(&song(format, 2, 480, &[&one, &half])), Ok(1000));
        }
        assert_eq!(millis(&song(1, 1, 480, &[&half, &one])), Ok(500));
        assert_eq!(millis(&song(1, 0, 480, &[&half])), Ok(0));
        // SMPTE の時刻はテンポによらず、29 枚は 30 枚と同じ。
        let tempo = [&[0, 0xFF, 0x51, 3, 1, 0, 0], HALF, END].concat();
        for (division, expected) in [(0xE804, 5000), (0xE704, 4800), (0xE304, 4000), (0xE204, 4000), (0xEC04, 6000)] {
            assert_eq!(millis(&song(0, 1, division, &[&tempo])), Ok(expected), "{division:#x}");
        }
        // 長い見出しと RMID。
        let mut long = song(0, 1, 480, &[&half]);
        long[7] = 8;
        long.splice(14..14, [0, 0]);
        assert_eq!(millis(&long), Ok(500));
        assert_eq!(millis(&[b"RIFF\0\0\0\0RMIDdata\0\0\0\0".as_slice(), &song(0, 1, 480, &[&half])].concat()), Ok(500));
    }

    /// テンポは替わった所から効き、どのトラックに書いても全体に効く。
    #[test]
    fn tempo_changes_add_up() {
        let fast = [0, 0xFF, 0x51, 3, 0x03, 0xD0, 0x90];
        assert_eq!(millis(&song(0, 1, 480, &[&[HALF, &fast, HALF, END].concat()])), Ok(750));
        let later = [&[0x83, 0x60], &fast[1..], END].concat();
        assert_eq!(millis(&song(1, 2, 480, &[&[HALF, HALF, END].concat(), &later])), Ok(750));
        assert_eq!(millis(&song(0, 1, 480, &[&[&[0, 0xFF, 0x51, 3, 0, 0, 0], HALF, END].concat()])), Ok(0));
    }

    /// 壊れた中身は `Broken`、空は `Empty`、MIDI でない中身と測っていない分け方は止まる。
    #[test]
    fn broken_files_are_refused() {
        let half = [HALF, END].concat();
        let good = song(0, 1, 480, &[&half]);
        for cut in 4..good.len() {
            assert_eq!(length(&good[..cut]), Err(Unread::Broken), "{cut}");
        }
        assert_eq!(length(&[]), Err(Unread::Empty));
        let broken: [&[u8]; 6] = [HALF, &[0, 7, 100], &[0, 0xF1, 0], &[0, 0xF8], &[0, 0xFF, 0x51, 2, 7, 0xA1], &[0x80, 0x80, 0x80, 0x80, 0]];
        for track in broken {
            assert_eq!(length(&song(0, 1, 480, &[track])), Err(Unread::Broken), "{track:?}");
        }
        assert_eq!(length(&song(1, 3, 480, &[&half])), Err(Unread::Broken));
        let mut other = good.clone();
        other[14..18].copy_from_slice(b"XFIH");
        assert_eq!(length(&other), Err(Unread::Broken));
        assert_eq!(length(b"RIFF\0\0\0\0WAVEfmt "), Err(Unread::Unmeasured(QuartzCase::NotMidi)));
        assert_eq!(length(&song(0, 1, 0, &[&half])), Err(Unread::Unmeasured(QuartzCase::MidiDivision)));
    }
}
