//! 管理 (msacm32.dll) がゲストとやり取りする値の計算: ハンドルの番号、番地と大きさ、旗。

#[cfg(kani)]
mod proofs;
#[cfg(test)]
mod tests;

use crate::format::{Fields, TAG_GSM};
use crate::pcm::{Channels, Pcm};

/// 管理が渡すハンドルの種類。値の下の三ビットが種類を表すので、違う種類のハンドルは同じ値にならない。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Object {
    /// 駆動部 (HACMDRIVERID)。
    Driver,
    /// 開いた駆動部 (HACMDRIVER)。
    Open,
    /// 流れ (HACMSTREAM)。
    Stream,
    /// アプリが足した駆動部の、手続きへ渡す HDRVR。
    Module,
}

/// 一番目のハンドルの土台。
const FIRST: u32 = 0x0000_A000;
/// ハンドルの間隔。
const STEP: u32 = 8;

impl Object {
    /// 0 番目のハンドル。
    ///
    /// # 契約
    /// - 後: 種類ごとに下の三ビットが違う奇数 @kani(acm_handle_ordinals)
    #[flux_rs::spec(fn(Self) -> u32{v: v > 0})]
    const fn first(self) -> u32 {
        match self {
            Object::Driver => FIRST + 1,
            Object::Open => FIRST + 3,
            Object::Stream => FIRST + 5,
            Object::Module => FIRST + 7,
        }
    }

    /// `at` 番目のハンドル。
    ///
    /// # 契約
    /// - 拒む: 32 ビットで表せなければ `None`
    /// - 後: [`Object::ordinal`] が `at` を答える値。種類か番号が違えば値も違う @kani(acm_handle_ordinals)
    #[must_use]
    pub const fn handle(self, at: u32) -> Option<u32> {
        match at.checked_mul(STEP) {
            Some(past) => past.checked_add(self.first()),
            None => None,
        }
    }

    /// ハンドル `handle` の番号。
    ///
    /// # 契約
    /// - 拒む: この種類の値でなければ `None`
    /// - 後: 並びの中の番号 @kani(acm_handle_ordinals)
    #[must_use]
    pub const fn ordinal(self, handle: u32) -> Option<u32> {
        match handle.checked_sub(self.first()) {
            Some(past) if past % STEP == 0 => Some(past / STEP),
            Some(_) | None => None,
        }
    }
}

/// Windows に入っている駆動部の数。アプリが足した駆動部の番号は、その後ろに続く。
#[derive(Clone, Copy, Debug)]
pub struct Installed(pub u32);

/// アプリが足した駆動部の、足した順の番号。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Serial(pub u32);

impl Installed {
    /// 足した駆動部 `serial` の HACMDRIVERID。
    ///
    /// # 契約
    /// - 拒む: 32 ビットで表せなければ `None`
    /// - 後: 入っている駆動部の後ろの番号のハンドル @test(a_serial_comes_back_from_its_handle)
    #[must_use]
    pub const fn id(self, serial: Serial) -> Option<u32> {
        match self.0.checked_add(serial.0) {
            Some(at) => Object::Driver.handle(at),
            None => None,
        }
    }

    /// HACMDRIVERID `handle` の足した順の番号。
    ///
    /// # 契約
    /// - 拒む: 足した駆動部の値でなければ `None`
    /// - 後: [`Installed::id`] の戻し @test(a_serial_comes_back_from_its_handle)
    #[must_use]
    pub const fn serial(self, handle: u32) -> Option<Serial> {
        match Object::Driver.ordinal(handle) {
            Some(at) => match at.checked_sub(self.0) {
                Some(serial) => Some(Serial(serial)),
                None => None,
            },
            None => None,
        }
    }
}

/// ゲストの構造体の番地 (かバイト数) と、その中の欄の隔たり。
#[derive(Clone, Copy, Debug)]
pub struct Block(pub u32);

/// [`Block`] の初めからの隔たり。
#[derive(Clone, Copy, Debug)]
pub struct Offset(pub u32);

impl Block {
    /// 欄の番地 (32 ビットで回る)。
    ///
    /// # 契約
    /// - 後: 和の下の 32 ビット @test(a_field_is_the_sum)
    #[must_use]
    pub const fn field(self, by: Offset) -> u32 {
        self.0.wrapping_add(by.0)
    }

    /// 後ろに `by` のバイトを足した大きさ (32 ビットで止まる)。
    ///
    /// # 契約
    /// - 後: 飽和する和 @test(a_field_is_the_sum)
    #[must_use]
    pub const fn grown(self, by: Offset) -> u32 {
        self.0.saturating_add(by.0)
    }
}

/// 固定の欄と文字の欄を持つ説明の構造体。
#[derive(Clone, Copy, Debug)]
pub struct Layout {
    /// 文字でない欄のバイト数。
    pub head: u32,
    /// 文字の数。
    pub letters: u32,
}

impl Layout {
    /// 構造体のバイト数。`wide` なら一文字 2 バイト。
    ///
    /// # 契約
    /// - 後: 語の欄と文字の欄の和 (32 ビットで止まる) @test(a_wide_layout_counts_each_letter_twice)
    #[must_use]
    pub const fn full(self, wide: bool) -> u32 {
        let letters = if wide { self.letters.saturating_mul(2) } else { self.letters };
        self.head.saturating_add(letters)
    }
}

/// 圧縮の駆動部と変換だけの駆動部の数。
#[derive(Clone, Copy, Debug)]
pub struct Counts {
    /// 圧縮の駆動部。
    pub codecs: u32,
    /// 変換だけの駆動部。
    pub converters: u32,
}

impl Counts {
    /// 合わせた数。
    ///
    /// # 契約
    /// - 後: 飽和する和 @test(a_total_counts_both)
    #[must_use]
    pub const fn total(self) -> u32 {
        self.codecs.saturating_add(self.converters)
    }
}

/// ACMSTREAMHEADER_STATUSF_DONE。
pub const DONE: u32 = 0x0001_0000;
/// ACMSTREAMHEADER_STATUSF_PREPARED。
pub const PREPARED: u32 = 0x0002_0000;

/// 流れの頭の fdwStatus。
#[derive(Clone, Copy, Debug)]
pub struct Status(pub u32);

impl Status {
    /// DONE の印を下ろした値。
    ///
    /// # 契約
    /// - 後: 他のビットは変わらない @test(clearing_a_mark_keeps_the_rest)
    #[must_use]
    pub const fn undone(self) -> u32 {
        self.0 & !DONE
    }

    /// PREPARED の印を下ろした値。
    ///
    /// # 契約
    /// - 後: 他のビットは変わらない @test(clearing_a_mark_keeps_the_rest)
    #[must_use]
    pub const fn unprepared(self) -> u32 {
        self.0 & !PREPARED
    }
}

/// acmDriverAdd の旗で知っているもの: 種類 (下の三ビット) と ACM_DRIVERADDF_GLOBAL。
///
/// # 契約
/// - 後: 他のビットが無ければ真 @test(only_the_low_four_bits_add_a_driver)
#[must_use]
pub const fn addable(flags: u32) -> bool {
    flags & !0xF == 0
}

/// acmDriverAdd の旗の中の種類。
///
/// # 契約
/// - 後: 下の三ビット @test(only_the_low_four_bits_add_a_driver)
#[must_use]
pub const fn add_kind(flags: u32) -> u32 {
    flags & 7
}

/// fdwSupport の中の ACMDRIVERDETAILS_SUPPORTF_LOCAL。
///
/// # 契約
/// - 後: このプロセスだけの駆動部の印だけ @test(only_the_local_mark_stays)
#[must_use]
pub const fn local_part(support: u32) -> u32 {
    support & 0x4000_0000
}

/// 流れを開くときの、知らせの受け手の決め方。
#[derive(Clone, Copy, Debug)]
pub struct Listener {
    /// dwCallback。
    pub callback: u32,
    /// dwInstance。
    pub instance: u32,
    /// fdwOpen。
    pub flags: u32,
}

impl Listener {
    /// 受け取るか。
    ///
    /// # 契約
    /// - 後: ウィンドウと関数の受け手は番地が要り、同期の流れは番地も値も受け取らない @kani(acm_stream_listeners) @test(sake::guests acmedge::the_default_host_matches_windows)
    #[must_use]
    pub const fn listens(self) -> bool {
        // CALLBACK_TYPEMASK の中の CALLBACK_WINDOW と CALLBACK_FUNCTION、ACM_STREAMOPENF_ASYNC。
        let needs = matches!(self.flags & 0x0007_0000, 0x0001_0000 | 0x0003_0000);
        if needs && self.callback == 0 {
            return false;
        }
        self.flags & 2 != 0 || (self.callback == 0 && self.instance == 0)
    }
}

/// 変換の始めに駆動部へ渡す二つの形式の置き方。
#[derive(Clone, Copy, Debug)]
pub struct Formats {
    /// 元の形式のバイト数。
    pub given: u32,
    /// 先の形式のバイト数。
    pub room: u32,
}

impl Formats {
    /// 先の形式の始まりの隔たり。
    ///
    /// # 契約
    /// - 後: 元の大きさ (18 以上) の 4 の倍数への切り上げ @test(formats_are_laid_out_one_after_another)
    #[must_use]
    pub const fn second(self) -> u32 {
        let given = if self.given < 18 { 18 } else { self.given };
        given.saturating_add(3) & !3
    }

    /// 二つの形式の後ろの 4 バイトまでの大きさ。
    ///
    /// # 契約
    /// - 後: [`Formats::second`] と先の大きさと 4 の和 (32 ビットで止まる) @test(formats_are_laid_out_one_after_another)
    #[must_use]
    pub const fn size(self) -> u32 {
        self.second().saturating_add(self.room).saturating_add(4)
    }
}

/// G.711 の標準の欄。
///
/// # 契約
/// - 後: ブロックはチャンネルの数、平均はそれと周波数の (32 ビットで回る) 積 @kani(acm_law_shapes)
#[must_use]
pub const fn law_fields(tag: u16, pcm: Pcm) -> Fields {
    let (count, rate) = (pcm.channels.number(), pcm.rate.get());
    Fields { tag, channels: count, rate, average: rate.wrapping_mul(pcm.channels.count()), align: count, bits: 8 }
}

/// GSM 6.10 の一ブロックのバイト数。
pub const GSM_ALIGN: u16 = 65;
/// GSM 6.10 の一ブロックのフレームの数。
pub const GSM_SAMPLES: u16 = 320;

/// GSM 6.10 の標準の欄。
///
/// # 契約
/// - 拒む: 二つのチャンネルなら `None`
/// - 後: 平均は、周波数とブロックのバイト数の積を、フレームの数で割った切り捨ての値 @kani(acm_law_shapes)
#[must_use]
pub fn gsm_fields(pcm: Pcm) -> Option<Fields> {
    if pcm.channels != Channels::Mono {
        return None;
    }
    let bytes = u64::from(pcm.rate.get()).checked_mul(u64::from(GSM_ALIGN))?.checked_div(u64::from(GSM_SAMPLES))?;
    Some(Fields { tag: TAG_GSM, channels: 1, rate: pcm.rate.get(), average: u32::try_from(bytes).ok()?, align: GSM_ALIGN, bits: 0 })
}
