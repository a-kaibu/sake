//! 絵と音の復号器と、それを進める列。

use sake_save::Save;
use sake_mpeg1::{Audio, Broken, Payload, Video};

/// 組を続けて渡す、要素ストリームの復号器。
pub(super) trait Decoder: Sized {
    /// 組 `payloads` で始まる流れの復号器。頭のヘッダがまだ揃わなければ [`Broken::Cut`]。
    ///
    /// # 契約
    /// - 拒む: 頭のヘッダが揃わないか壊れていれば [`Broken`]
    /// - 後: 渡した組から復号できる @test(facts_are_ready_when_both_headers_are)
    fn open(payloads: &[Payload]) -> Result<Self, Broken>;

    /// 続きの組を渡す。
    ///
    /// # 契約
    /// - 後: 続きを復号できる @test(a_stream_in_pieces_gives_every_picture_and_sample)
    #[flux_rs::spec(fn(&mut Self, &Payload))]
    fn more(&mut self, payload: &Payload);
}

impl Decoder for Video {
    /// # 契約
    /// - 拒む: 頭のヘッダが揃わないか壊れていれば [`Broken`]
    /// - 後: 組の時刻を覚えた復号器 @test(times_are_the_measured_ones)
    fn open(payloads: &[Payload]) -> Result<Video, Broken> {
        Video::timed(payloads)
    }

    /// # 契約
    /// - 後: 続きを復号できる @test(a_stream_in_pieces_gives_every_picture_and_sample)
    #[flux_rs::spec(fn(&mut Video, &Payload))]
    fn more(&mut self, payload: &Payload) {
        self.feed(payload);
    }
}

impl Decoder for Audio {
    /// # 契約
    /// - 拒む: 頭のヘッダが揃わないか壊れていれば [`Broken`]
    /// - 後: 組の中身をつないだ復号器 @test(a_stream_in_pieces_gives_every_picture_and_sample)
    fn open(payloads: &[Payload]) -> Result<Audio, Broken> {
        Audio::open(payloads.iter().flat_map(|payload| payload.data.iter().copied()).collect())
    }

    /// # 契約
    /// - 後: 続きを復号できる @test(a_stream_in_pieces_gives_every_picture_and_sample)
    #[flux_rs::spec(fn(&mut Audio, &Payload))]
    fn more(&mut self, payload: &Payload) {
        self.feed(&payload.data);
    }
}

/// 映像か音の要素ストリームの復号。
#[derive(Clone, Debug, Save)]
pub(super) enum Track<D> {
    /// 頭のヘッダが揃うまで溜めた組。
    #[save(1)]
    Waiting(#[save(1)] Vec<Payload>),
    /// 復号している。
    #[save(2)]
    Open(#[save(1)] D),
}

impl<D: Decoder> Track<D> {
    /// 続きの組 `payload` を、開いていれば渡し、まだなら溜めて開いてみる。
    ///
    /// # 契約
    /// - 拒む: 頭のヘッダが壊れていれば [`Broken`]
    /// - 後: 頭のヘッダが揃えば `Open` @test(facts_are_ready_when_both_headers_are)
    /// - 失敗: 変えうる self — 組を溜めた後で開けない
    pub(super) fn put(&mut self, payload: Payload) -> Result<(), Broken> {
        match self {
            Track::Open(decoder) => decoder.more(&payload),
            Track::Waiting(waiting) => {
                waiting.push(payload);
                match D::open(waiting) {
                    Ok(decoder) => *self = Track::Open(decoder),
                    Err(Broken::Cut) => {}
                    Err(broken) => return Err(broken),
                }
            }
        }
        Ok(())
    }

    /// 開いた復号器。
    ///
    /// # 契約
    /// - 拒む: まだ開いていなければ `None`
    /// - 後: 復号器 @test(facts_are_ready_when_both_headers_are)
    pub(super) const fn opened(&self) -> Option<&D> {
        match self {
            Track::Open(decoder) => Some(decoder),
            Track::Waiting(_) => None,
        }
    }
}
