//! 多重化されたストリーム (ISO/IEC 11172-1) を、映像と音の要素ストリームに分ける。

use crate::Broken;
use crate::bits::Bits;

/// 90 kHz を単位とする見せる時刻 (33 ビット)。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
pub struct Ticks(u64);

impl Ticks {
    /// 90 kHz の数。
    ///
    /// # 契約
    /// - 後: 33 ビットに収まる数 @test(packets_split_by_their_stream)
    ///
    /// 篩型で絞らない: 切れ端はどの長さでも (読むだけ)
    #[must_use]
    #[flux_rs::spec(fn(Self) -> u64)]
    pub const fn count(self) -> u64 {
        self.0
    }

    /// `count` だけ後の時刻。
    ///
    /// # 契約
    /// - 拒む: 64 ビットを越えれば `None`
    /// - 後: 二つの数の和 @test(the_last_picture_is_the_last_shown)
    ///
    /// 篩型で絞らない: 数はどの値でも (越えれば断る)
    #[must_use]
    #[flux_rs::spec(fn(Self, u64) -> Option<Ticks>)]
    pub const fn after(self, count: u64) -> Option<Ticks> {
        match self.0.checked_add(count) {
            Some(sum) => Some(Ticks(sum)),
            None => None,
        }
    }
}

/// 一つの組の中身。
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Payload {
    /// 組に書かれた見せる時刻。
    pub start: Option<Ticks>,
    /// 中身。
    pub data: Vec<u8>,
}

/// 一つの要素ストリーム。
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Elementary {
    /// 中身。
    pub data: Vec<u8>,
    /// 最初に書かれた見せる時刻。
    pub start: Option<Ticks>,
}

/// 分けた映像と音。
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Streams {
    /// 最初の映像のストリーム。
    pub video: Option<Elementary>,
    /// 最初の音のストリーム。
    pub audio: Option<Elementary>,
}

/// 選んでいるストリーム: 番号と、取り出していない組。
type Chosen = Option<(u8, Vec<Payload>)>;

/// システムヘッダに書かれた、あるはずのストリーム。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Declared {
    /// 映像。
    pub video: bool,
    /// 音。
    pub audio: bool,
}

/// 続けて渡される多重化されたストリームを、映像と音に分ける途中。
#[derive(Clone, Debug, Default)]
pub struct Splitter {
    /// まだ組の終わりまで来ていない、渡された中身。
    rest: Vec<u8>,
    /// パックの頭を見たか。
    begun: bool,
    video: Chosen,
    audio: Chosen,
    /// 最初のパックに書かれた速さ。
    speed: Option<u32>,
    declared: Declared,
}

impl Splitter {
    /// 続きの `data` を渡す。
    ///
    /// # 契約
    /// - 拒む: 初めの 4 バイトがパックの頭 (00 00 01 BA) でなければ [`Broken::Header`]、組の頭が仕様の外なら [`Broken`]
    /// - 後: 終わりまで来た組の中身を、番号が最初に現れた映像と音につなぐ。渡す区切りに依らない @test(any_cut_of_the_stream_splits_the_same)
    /// - 変える: self
    /// - 失敗: 変えうる self — 壊れた組の手前まで分ける @test(packets_split_by_their_stream)
    ///
    /// 篩型で絞らない: 切れ端はどの長さでも (読むだけ)
    #[flux_rs::spec(fn(&mut Self, &[u8]) -> Result<(), Broken>)]
    pub fn feed(&mut self, data: &[u8]) -> Result<(), Broken> {
        self.rest.extend_from_slice(data);
        self.separate(false)
    }

    /// 渡し終えた。途中で終わる最後の組は、ある分だけを使う。
    ///
    /// # 契約
    /// - 拒む: パックの頭が無ければ [`Broken::Header`]、組の頭が途中で終わるか仕様の外なら [`Broken`]
    /// - 後: 渡された全ての組の中身を分け終える @test(packets_split_by_their_stream)
    /// - 変える: self
    /// - 失敗: 変えうる self — 壊れた組の手前まで分ける @test(packets_split_by_their_stream)
    pub fn finish(&mut self) -> Result<(), Broken> {
        self.separate(true)
    }

    /// 同じ映像と音のストリームを、途中からの中身で分け直すもの。
    ///
    /// # 契約
    /// - 後: 選んだ番号だけを引き継ぐ。最初に渡す中身は、組の途中から始まってよい @test(a_tail_splits_from_its_first_packet)
    #[must_use]
    pub fn resumed(&self) -> Splitter {
        let empty = |chosen: &Chosen| chosen.as_ref().map(|(id, _)| (*id, Vec::new()));
        Splitter { begun: true, video: empty(&self.video), audio: empty(&self.audio), ..Splitter::default() }
    }

    /// 最初のパックに書かれた、流れの速さ (毎秒 50 バイトを 1 とする)。
    ///
    /// # 契約
    /// - 拒む: まだ見ていなければ `None`
    /// - 後: 22 ビットの速さ @test(the_heads_tell_the_speed_and_the_streams)
    ///
    /// 篩型で絞らない: 速さは読んだままの値
    #[must_use]
    #[flux_rs::spec(fn(&Self) -> Option<u32>)]
    pub const fn speed(&self) -> Option<u32> {
        self.speed
    }

    /// システムヘッダに書かれたストリーム。
    ///
    /// # 契約
    /// - 後: 映像と音の番号があったか。システムヘッダをまだ見ていなければ、どちらも偽 @test(the_heads_tell_the_speed_and_the_streams)
    #[must_use]
    pub const fn declared(&self) -> Declared {
        self.declared
    }

    /// 前に取り出してから分けた映像の組。
    ///
    /// # 契約
    /// - 後: 取り出した組は残らない。映像がまだ無ければ空 @test(any_cut_of_the_stream_splits_the_same)
    /// - 変える: self
    pub fn take_video(&mut self) -> Vec<Payload> {
        taken(&mut self.video)
    }

    /// 前に取り出してから分けた音の組。
    ///
    /// # 契約
    /// - 後: 取り出した組は残らない。音がまだ無ければ空 @test(any_cut_of_the_stream_splits_the_same)
    /// - 変える: self
    pub fn take_audio(&mut self) -> Vec<Payload> {
        taken(&mut self.audio)
    }

    /// 溜まった中身から、終わりまで来た組を分ける。`ended` なら、途中で終わる組もある分だけ分ける。
    ///
    /// # 契約
    /// - 拒む: パックの頭で始まらなければ [`Broken::Header`]、組の頭が仕様の外なら [`Broken`]
    /// - 後: 分けた組は溜まりから消える @test(any_cut_of_the_stream_splits_the_same)
    /// - 変える: self
    /// - 失敗: 変えうる self — 壊れた組の手前まで分ける
    fn separate(&mut self, ended: bool) -> Result<(), Broken> {
        let whole = std::mem::take(&mut self.rest);
        if !self.begun {
            if whole.len() < 4 && !ended {
                self.rest = whole;
                return Ok(());
            }
            if !whole.starts_with(&[0, 0, 1, 0xba]) {
                return Err(Broken::Header);
            }
            self.begun = true;
        }
        let mut rest = whole.as_slice();
        while let Some((unit, after)) = Unit::read(rest, ended)? {
            rest = after;
            let (id, packet, chosen) = match unit {
                Unit::Video(id, packet) => (id, packet, &mut self.video),
                Unit::Audio(id, packet) => (id, packet, &mut self.audio),
                Unit::Pack(speed) => {
                    self.speed = self.speed.or(Some(speed));
                    continue;
                }
                Unit::System(declared) => {
                    self.declared = declared;
                    continue;
                }
                Unit::Other => continue,
            };
            let (chosen, packets) = chosen.get_or_insert_with(|| (id, Vec::new()));
            if *chosen == id {
                let (start, payload) = read_packet(packet)?;
                packets.push(Payload { start, data: payload.to_vec() });
            }
        }
        self.rest = rest.to_vec();
        Ok(())
    }
}

/// 選んでいるストリームの、溜まった組を取り出す。
///
/// # 契約
/// - 後: 取り出した組は残らない @test(any_cut_of_the_stream_splits_the_same)
/// - 変える: chosen
fn taken(chosen: &mut Chosen) -> Vec<Payload> {
    chosen.as_mut().map_or_else(Vec::new, |(_, packets)| std::mem::take(packets))
}

/// 開始符号で始まる一つの部分。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Unit<'a> {
    /// 映像の組: 番号と、長さの後の中身。
    Video(u8, &'a [u8]),
    /// 音の組。
    Audio(u8, &'a [u8]),
    /// パックの頭: 流れの速さ。
    Pack(u32),
    /// システムヘッダ。
    System(Declared),
    /// 詰め物・私用のストリームなど。
    Other,
}

impl Unit<'_> {
    /// `data` の最初の部分と、その後。
    ///
    /// # 契約
    /// - 拒む: `ended` なのに組の長さが途中で終われば [`Broken::Cut`]
    /// - 後: 開始符号が無いか、`ended` でなく部分の終わりがまだ無ければ `None` @test(packets_split_by_their_stream)
    ///
    /// 篩型で絞らない: 切れ端はどの長さでも (読むだけ)
    #[flux_rs::spec(fn(&[u8], bool) -> Result<Option<(Unit, &[u8])>, Broken>)]
    fn read(data: &[u8], ended: bool) -> Result<Option<(Unit<'_>, &[u8])>, Broken> {
        let Some(at) = data.windows(3).position(|three| three == [0, 0, 1]) else { return Ok(None) };
        let after = data.get(at.saturating_add(3)..).ok_or(Broken::Cut)?;
        let Some((&id, body)) = after.split_first() else { return Ok(None) };
        if id == 0xba {
            // 時刻の 5 バイトの後に、印に挟まれた 22 ビットの速さ。
            let Some((head, next)) = body.split_first_chunk::<8>() else { return Ok(if ended { Some((Unit::Other, body)) } else { None }) };
            let [_, _, _, _, _, high, middle, low] = *head;
            return Ok(Some((Unit::Pack(u32::from_be_bytes([0, high, middle, low]) >> 1 & 0x3f_ffff), next)));
        }
        // 詰め物・私用のストリーム・システムヘッダ (BB〜BF、F0〜FF) も長さを持つ。他は次の開始符号まで。
        if !(0xbb..=0xff).contains(&id) {
            return Ok(Some((Unit::Other, body)));
        }
        let Some((packet, next)) = sized(body, ended)? else { return Ok(None) };
        let unit = match id {
            0xe0..=0xef => Unit::Video(id, packet),
            0xc0..=0xdf => Unit::Audio(id, packet),
            0xbb => Unit::System(read_declared(packet)),
            _ => Unit::Other,
        };
        Ok(Some((unit, next)))
    }
}

impl Streams {
    /// 多重化されたストリーム `data` の全体を分ける。
    ///
    /// # 契約
    /// - 拒む: パックの頭 (00 00 01 BA) で始まらなければ [`Broken::Header`]、組の頭が仕様の外なら [`Broken`]
    /// - 後: 番号が最初に現れた映像と音の、全ての組の中身をつないだもの @test(packets_split_by_their_stream)
    ///
    /// 篩型で絞らない: 切れ端はどの長さでも (読むだけ)
    #[flux_rs::spec(fn(&[u8]) -> Result<Streams, Broken>)]
    pub fn of(data: &[u8]) -> Result<Streams, Broken> {
        let mut splitter = Splitter { rest: data.to_vec(), ..Splitter::default() };
        splitter.finish()?;
        let stream = |chosen: Chosen| chosen.map(|(_, packets)| Elementary { start: packets.iter().find_map(|packet| packet.start), data: packets.into_iter().flat_map(|packet| packet.data).collect() });
        Ok(Streams { video: stream(splitter.video), audio: stream(splitter.audio) })
    }
}

/// システムヘッダの中身から、あるはずのストリームを読む (2.4.3.2 節)。
///
/// # 契約
/// - 後: 6 バイトの上限と印の後に 3 バイトずつ並ぶ、番号の中の映像と音 @test(the_heads_tell_the_speed_and_the_streams)
///
/// 篩型で絞らない: 切れ端はどの長さでも (読むだけ)
#[flux_rs::spec(fn(&[u8]) -> Declared)]
fn read_declared(packet: &[u8]) -> Declared {
    let ids = || packet.get(6..).unwrap_or_default().as_chunks::<3>().0.iter().map(|[id, ..]| *id);
    Declared { video: ids().any(|id| (0xe0..=0xef).contains(&id)), audio: ids().any(|id| (0xc0..=0xdf).contains(&id)) }
}

/// 長さとその分の中身と、その後。
type Sized<'a> = Option<(&'a [u8], &'a [u8])>;

/// 2 バイトの長さとその中身に分ける。`ended` なら、途中で終わる最後の組はある分だけ。
///
/// # 契約
/// - 拒む: `ended` なのに長さが無ければ [`Broken::Cut`]
/// - 後: (中身, その後)。`ended` でなく、まだ揃っていなければ `None` @test(packets_split_by_their_stream) @test(any_cut_of_the_stream_splits_the_same)
///
/// 篩型で絞らない: 切れ端はどの長さでも (読むだけ)
#[flux_rs::spec(fn(&[u8], bool) -> Result<Option<(&[u8], &[u8])>, Broken>)]
fn sized(data: &[u8], ended: bool) -> Result<Sized<'_>, Broken> {
    let Some((length, body)) = data.split_first_chunk::<2>() else {
        return if ended { Err(Broken::Cut) } else { Ok(None) };
    };
    let length = usize::from(u16::from_be_bytes(*length));
    match body.split_at_checked(length) {
        None if ended => Ok(Some((body, &[]))),
        parts => Ok(parts),
    }
}

/// 組の頭 (2.4.3.3 節) を読む。
///
/// # 契約
/// - 拒む: 途中で終われば [`Broken::Cut`]、印が仕様の外なら [`Broken::Header`]
/// - 後: 見せる時刻 (あれば) と中身 @test(packets_split_by_their_stream)
///
/// 篩型で絞らない: 切れ端はどの長さでも (読むだけ)
#[flux_rs::spec(fn(&[u8]) -> Result<(Option<Ticks>, &[u8]), Broken>)]
fn read_packet(packet: &[u8]) -> Result<(Option<Ticks>, &[u8]), Broken> {
    let stuffing = packet.iter().take_while(|byte| **byte == 0xff).count();
    let mut rest = packet.get(stuffing..).ok_or(Broken::Cut)?;
    if rest.first().is_some_and(|byte| byte >> 6 == 1) {
        // 受け側の入れ物の大きさ。
        rest = rest.get(2..).ok_or(Broken::Cut)?;
    }
    let (skip, timed) = match rest.first().ok_or(Broken::Cut)? {
        0x20..=0x2f => (5, true),
        0x30..=0x3f => (10, true),
        0x0f => (1, false),
        _ => return Err(Broken::Header),
    };
    let start = if timed { Some(read_ticks(&mut Bits::new(rest))?) } else { None };
    Ok((start, rest.get(skip..).ok_or(Broken::Cut)?))
}

/// 4 ビットの印の後の、3・15・15 ビットに分けた時刻を読む。
///
/// # 契約
/// - 拒む: 途中で終われば [`Broken::Cut`]
/// - 後: 33 ビットの時刻 @test(packets_split_by_their_stream)
/// - 変える: bits
/// - 失敗: 変えうる bits — 読めた所まで進む
fn read_ticks(bits: &mut Bits<'_>) -> Result<Ticks, Broken> {
    bits.skip(4)?;
    let high = u64::from(bits.take(3)?);
    bits.skip(1)?;
    let middle = u64::from(bits.take(15)?);
    bits.skip(1)?;
    let low = u64::from(bits.take(15)?);
    Ok(Ticks((high << 30).saturating_add(middle << 15).saturating_add(low)))
}

#[cfg(test)]
mod tests;
