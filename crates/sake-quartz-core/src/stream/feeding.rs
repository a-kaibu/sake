//! 流れへデータを足し、絵と音を取り出す。

use sake_num::{Absent, OrAbsent as _};
use sake_mpeg1::{Audio, Frame, Payload, Video, last_shown, sound_end};
use sake_raster::division::floor_div;
use super::*;

impl Default for Stream {
    /// 調べ始める動画。
    ///
    /// # 契約
    /// - 後: 何も渡していない @test(facts_are_ready_when_both_headers_are)
    fn default() -> Stream {
        Stream { stage: Stage::Examined(Heads::default()), going: Going::default() }
    }
}

impl Stream {
    /// 続きの `data` を渡す。
    ///
    /// # 契約
    /// - 拒む: MPEG-1 のシステムストリームでないか、組か頭のヘッダが壊れていれば [`Unplayable::Broken`]
    /// - 後: 終わりまで来た組の中身が、映像と音の復号に渡る @test(a_stream_in_pieces_gives_every_picture_and_sample)
    /// - 失敗: 変えうる self — 壊れた組の手前まで渡す
    #[flux_rs::spec(fn(&mut Self, &[u8]) -> Result<(), Unplayable>)]
    pub fn feed(&mut self, data: &[u8]) -> Result<(), Unplayable> {
        self.going.splitter.feed(data)?;
        self.hand_over()
    }

    /// 全てを渡し終えた。
    ///
    /// # 契約
    /// - 拒む: 途中で終わる最後の組が壊れていれば [`Unplayable::Broken`]
    /// - 後: この後の復号は、足りなければ終わりと答える @test(a_stream_in_pieces_gives_every_picture_and_sample)
    /// - 失敗: 変えうる self — 終わりにした後で、最後の組を渡せない
    pub fn end(&mut self) -> Result<(), Unplayable> {
        self.going.ended = true;
        self.going.splitter.finish()?;
        self.hand_over()
    }

    /// 分けた組を復号器へ渡す。調べている間は、最初の時刻を覚える。
    ///
    /// 並びの終わりの符号だけの組は、復号器の絵を終わらせない (guest/dstimes.ja-golden の clip closed)。
    ///
    /// # 契約
    /// - 拒む: 頭のヘッダが壊れていれば [`Unplayable::Broken`]
    /// - 後: 分ける側に溜まった組は無い @test(a_stream_in_pieces_gives_every_picture_and_sample) @test(a_lone_end_code_does_not_end_the_pictures)
    /// - 失敗: 変えうる self — 映像を渡した後で音を渡せない
    pub(super) fn hand_over(&mut self) -> Result<(), Unplayable> {
        let Going { splitter, video, audio, lone_end, quiet, .. } = &mut self.going;
        let (pictures, sounds) = (splitter.take_video(), splitter.take_audio());
        let first = |payloads: &[Payload]| payloads.iter().find_map(|payload| payload.start);
        if let Stage::Examined(Heads { picture, sound, .. }) = &mut self.stage {
            *picture = picture.or(first(&pictures));
            *sound = sound.or(first(&sounds));
        }
        if matches!(audio, Track::Waiting(waiting) if waiting.is_empty()) {
            *quiet = first(&sounds);
        }
        for payload in pictures {
            if payload.data == SEQUENCE_END {
                *lone_end = true;
            } else {
                video.put(payload)?;
            }
        }
        for payload in sounds {
            audio.put(payload)?;
        }
        Ok(())
    }

    /// 復号器の溜まりが足りていて、続きを読まずに待ってよいか。
    ///
    /// # 契約
    /// - 後: 開いた全ての復号器に、決めた量より多く溜まっている @test(reading_goes_on_while_any_side_is_hungry)
    pub fn full(&self) -> bool {
        enough(self.going.video.opened().map(Video::unread), self.going.audio.opened().map(Audio::unread))
    }

    /// 決まった、頭と終わりから分かること。
    ///
    /// # 契約
    /// - 拒む: まだ調べている間は [`Unplayable::Unexamined`]
    /// - 後: [`Stream::rewind`] が決めた値 @test(times_are_the_measured_ones)
    pub(super) const fn known(&self) -> Result<&Facts, Unplayable> {
        match &self.stage {
            Stage::Known(facts) => Ok(facts),
            Stage::Examined(_) => Err(Unplayable::Unexamined),
        }
    }

    /// 次の絵を復号する。
    ///
    /// # 契約
    /// - 拒む: 絵が壊れているか、調べる途中か、最初の絵に時刻が無ければ [`Unplayable`]
    /// - 後: 復号できれば [`Stream::frame`] が次の絵になり、見せる時刻を返す。組に時刻の無い絵は、前の絵の一枚分の後 @test(times_are_the_measured_ones) @test(a_stream_in_pieces_gives_every_picture_and_sample)
    /// - 失敗: 変えうる self — 壊れた絵の手前まで進む
    pub fn picture(&mut self) -> Result<Progress<Moment>, Unplayable> {
        let facts = self.known()?;
        let (origin, period) = (facts.origin, facts.pictures.as_ref().map(|pictures| pictures.period).absent(Absent::NotFound, Moment(0)));
        let flow = &mut self.going;
        let made = match &mut flow.video {
            Track::Open(video) => video.next_picture()?,
            Track::Waiting(_) => None,
        };
        let Some(picture) = made else {
            let left = flow.lone_end || flow.video.opened().is_some_and(Video::leaves_pictures);
            return Ok(match (flow.ended, left) {
                (false, _) => Progress::Wants,
                (true, true) => Progress::Cut,
                (true, false) => Progress::Over,
            });
        };
        let from = match (picture.start, &flow.shown) {
            (Some(start), _) => Moment::between(origin, start),
            (None, Some(before)) => before.from.0.checked_add(period.0).map(Moment),
            (None, None) => None,
        }
        .ok_or(Unplayable::Untimed)?;
        flow.shown = Some(Shown { frame: picture.frame, from });
        Ok(Progress::Made(from))
    }

    /// 最後に復号した絵。
    ///
    /// # 契約
    /// - 拒む: まだ一つも復号していなければ `None`
    /// - 後: [`Stream::picture`] が最後に復号した絵 @test(a_stream_in_pieces_gives_every_picture_and_sample)
    #[must_use]
    pub fn frame(&self) -> Option<&Frame> {
        self.going.shown.as_ref().map(|shown| &*shown.frame)
    }

    /// 次の PCM (16 ビット、二つの並びなら左・右の順) を、多くて `most` バイト。
    ///
    /// # 契約
    /// - 拒む: フレームが壊れているか、調べる途中なら [`Unplayable`]
    /// - 後: 流れの時刻 0 からの標本の続き。最初の音の時刻までは無音。`most` が 0 でなければ、出せたバイトは空でない @test(a_stream_in_pieces_gives_every_picture_and_sample) @test(the_sound_waits_for_its_time)
    /// - 失敗: 変えうる self — 壊れたフレームの手前まで進む
    #[flux_rs::spec(fn(&mut Self, usize) -> Result<Progress<Vec<u8>>, Unplayable>)]
    pub fn sound(&mut self, most: usize) -> Result<Progress<Vec<u8>>, Unplayable> {
        let origin = self.known()?.origin;
        let flow = &mut self.going;
        if let (Track::Open(audio), Some(start)) = (&flow.audio, flow.quiet.take()) {
            let header = audio.header();
            let Moment(late) = Moment::between(origin, start).ok_or(Unplayable::Untimed)?;
            let samples = late.checked_mul(i64::from(header.rate)).and_then(|count| usize::try_from(floor_div(count, SECOND)).ok()).ok_or(Unplayable::Untimed)?;
            flow.ready.extend(std::iter::repeat_n(0, samples.saturating_mul(usize::from(count_of(header.channels))).saturating_mul(2)));
        }
        if flow.ready.is_empty() {
            let made = match &mut flow.audio {
                Track::Open(audio) => audio.next_frame()?,
                Track::Waiting(_) => None,
            };
            let Some(samples) = made else { return Ok(if flow.ended { Progress::Over } else { Progress::Wants }) };
            flow.ready.extend(samples.into_iter().flat_map(i16::to_le_bytes));
        }
        let count = most.min(flow.ready.len());
        Ok(Progress::Made(flow.ready.drain(..count).collect()))
    }

    /// 映像の形。
    ///
    /// # 契約
    /// - 拒む: 画素が正方形でないか、一秒 60 枚なら [`Unplayable::Shape`]
    /// - 後: 並びの頭と最初の絵の組の頭の内容。どちらかがまだ無ければ `None` @test(facts_are_ready_when_both_headers_are)
    pub(super) fn pictures(&self) -> Result<Option<Pictures>, Unplayable> {
        let Some(video) = self.going.video.opened() else { return Ok(None) };
        let Some(time_code) = video.group_time() else { return Ok(None) };
        let sequence = video.sequence();
        let code = usize::try_from(sequence.rate_code).ok().and_then(|code| code.checked_sub(1));
        let period = code.and_then(|code| PERIODS.get(code)).filter(|_| sequence.shape == 1).ok_or(Unplayable::Shape)?;
        Ok(Some(Pictures {
            width: sequence.size.width(),
            height: sequence.size.height(),
            bit_rate: sequence.bit_rate.saturating_mul(400),
            time_code,
            period: Moment(*period),
            header: sequence.header.clone(),
        }))
    }

    /// 音の形。
    ///
    /// # 契約
    /// - 拒む: 音の頭がまだ無ければ `None`
    /// - 後: 最初のフレームの速さと並びの数 @test(facts_are_ready_when_both_headers_are)
    pub(super) fn sounds(&self) -> Option<Sounds> {
        self.going.audio.opened().map(|audio| Sounds { rate: audio.header().rate, channels: count_of(audio.header().channels) })
    }

    /// ファイルの終わりの塊の続き `data` を渡す。塊は組の途中から始まってよい。
    ///
    /// # 契約
    /// - 拒む: 組の頭が壊れていれば [`Unplayable::Broken`]。頭を調べ終えていれば [`Unplayable::Unexamined`]
    /// - 後: [`Facts::length`] に数える @test(the_length_is_the_measured_one)
    /// - 失敗: 変えうる self — 壊れた組の手前まで渡す
    #[flux_rs::spec(fn(&mut Self, &[u8]) -> Result<(), Unplayable>)]
    pub fn tail(&mut self, data: &[u8]) -> Result<(), Unplayable> {
        let Stage::Examined(heads) = &mut self.stage else { return Err(Unplayable::Unexamined) };
        heads.tail.get_or_insert_with(|| self.going.splitter.resumed()).feed(data)?;
        Ok(())
    }

    /// 流れの初めへ戻す。
    ///
    /// # 契約
    /// - 拒む: 調べている途中で、まだ分からないか流せなければ [`Unplayable`]
    /// - 後: 分かったことは残り、何も渡していない流れになる @test(a_stream_in_pieces_gives_every_picture_and_sample)
    pub fn rewind(&mut self) -> Result<(), Unplayable> {
        if let Stage::Examined(_) = self.stage {
            self.stage = Stage::Known(self.facts()?.ok_or(Unplayable::Untimed)?);
        }
        self.going = Going::default();
        Ok(())
    }

    /// 頭と終わりから分かること。
    ///
    /// 映像と音の両方の頭が揃うか、全てを渡し終えるまでは分からない。
    ///
    /// # 契約
    /// - 拒む: システムヘッダにあるものが無ければ [`Unplayable::Absent`]、時刻が無ければ [`Unplayable::Untimed`]、形が測っていないものなら [`Unplayable::Shape`]
    /// - 後: 続きを読まずに答えられれば分かったこと、他は `None` @test(facts_are_ready_when_both_headers_are) @test(the_length_is_the_measured_one)
    pub fn facts(&self) -> Result<Option<Facts>, Unplayable> {
        let heads = match &self.stage {
            Stage::Known(facts) => return Ok(Some(facts.clone())),
            Stage::Examined(heads) => heads,
        };
        let (pictures, sounds) = (self.pictures()?, self.sounds());
        if !self.going.ended && (pictures.is_none() || sounds.is_none()) {
            return Ok(None);
        }
        let declared = self.going.splitter.declared();
        if (declared.video && pictures.is_none()) || (declared.audio && sounds.is_none()) || (pictures.is_none() && sounds.is_none()) {
            return Err(Unplayable::Absent);
        }
        let (picture, sound) = (heads.picture, heads.sound);
        if (pictures.is_some() && picture.is_none()) || (sounds.is_some() && sound.is_none()) {
            return Err(Unplayable::Untimed);
        }
        let origin = picture.into_iter().chain(sound).min().ok_or(Unplayable::Untimed)?;
        let length = match heads.tail.clone() {
            None => Moment(0),
            Some(mut tail) => {
                // 途中で終わる最後の組も、ある分だけ数える。
                tail.finish()?;
                let rate = self.going.video.opened().map(|video| video.sequence().rate);
                let picture = rate.and_then(|rate| last_shown(&tail.take_video(), rate));
                let last = picture.max(sound_end(&tail.take_audio())).ok_or(Unplayable::Untimed)?;
                Moment::between(origin, last).ok_or(Unplayable::Untimed)?
            }
        };
        let speed = self.going.splitter.speed().ok_or(Unplayable::Broken)?;
        Ok(Some(Facts { pictures, sounds, tail: speed.saturating_mul(TAIL_BYTES), length, origin }))
    }
}
