//! 多重化されたストリーム (ISO/IEC 11172-1) を、映像と音の要素ストリームに分ける。

mod packet;
use self::packet::{read_declared, sized, read_packet};
use sake_num::{Absent, OrAbsent as _};
use sake_save::Save;
use crate::Broken;

/// 90 kHz を単位とする見せる時刻 (33 ビット)。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Save)]
pub struct Ticks(u64);

impl Ticks {
    /// 90 kHz の数。
    ///
    /// # 契約
    /// - 後: 33 ビットに収まる数 @test(packets_split_by_their_stream)
    #[must_use]
    pub const fn count(self) -> u64 {
        self.0
    }

    /// `count` だけ後の時刻。
    ///
    /// # 契約
    /// - 拒む: 64 ビットを越えれば `None`
    /// - 後: 二つの数の和 @test(the_last_picture_is_the_last_shown)
    #[must_use]
    pub const fn after(self, count: u64) -> Option<Ticks> {
        match self.0.checked_add(count) {
            Some(sum) => Some(Ticks(sum)),
            None => None,
        }
    }
}

/// 一つの組の中身。
#[derive(Clone, Debug, Default, PartialEq, Eq, Save)]
pub struct Payload {
    /// 組に書かれた見せる時刻。
    pub start: Option<Ticks>,
    /// 中身。
    pub data: Vec<u8>,
}

/// 一つの要素ストリーム。
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Elementary {
    /// 音のストリームの、最後のフレームが終わる時刻 ([`crate::sound_end`])。映像と、時刻の無い音は `None`。
    pub sounded: Option<Ticks>,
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
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Save)]
pub struct Declared {
    /// 映像。
    pub video: bool,
    /// 音。
    pub audio: bool,
}

/// 続けて渡される多重化されたストリームを、映像と音に分ける途中。
#[derive(Clone, Debug, Default, Save)]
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
    /// - 失敗: 変えうる self — 壊れた組の手前まで分ける @test(packets_split_by_their_stream)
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
    #[must_use]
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
    pub fn take_video(&mut self) -> Vec<Payload> {
        taken(&mut self.video)
    }

    /// 前に取り出してから分けた音の組。
    ///
    /// # 契約
    /// - 後: 取り出した組は残らない。音がまだ無ければ空 @test(any_cut_of_the_stream_splits_the_same)
    pub fn take_audio(&mut self) -> Vec<Payload> {
        taken(&mut self.audio)
    }

    /// 溜まった中身から、終わりまで来た組を分ける。`ended` なら、途中で終わる組もある分だけ分ける。
    ///
    /// # 契約
    /// - 拒む: パックの頭で始まらなければ [`Broken::Header`]、組の頭が仕様の外なら [`Broken`]
    /// - 後: 分けた組は溜まりから消える @test(any_cut_of_the_stream_splits_the_same)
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
fn taken(chosen: &mut Chosen) -> Vec<Payload> {
    chosen.as_mut().map(|(_, packets)| std::mem::take(packets)).absent_with(Absent::NotFound, Vec::new)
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
    pub fn of(data: &[u8]) -> Result<Streams, Broken> {
        let mut splitter = Splitter { rest: data.to_vec(), ..Splitter::default() };
        splitter.finish()?;
        let stream = |chosen: Chosen, end: fn(&[Payload]) -> Option<Ticks>| {
            chosen.map(|(_, packets)| Elementary { sounded: end(&packets), start: packets.iter().find_map(|packet| packet.start), data: packets.into_iter().flat_map(|packet| packet.data).collect() })
        };
        Ok(Streams { video: stream(splitter.video, |_| None), audio: stream(splitter.audio, crate::sound_end) })
    }
}

#[cfg(test)]
mod tests;
