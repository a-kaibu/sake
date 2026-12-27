//! ゲームの作った流れ (IStream) の PNG から WICDecodeMetadataCacheOnDemand のデコーダーを作るまでの、流れの呼び順。
//!
//! ゲームの流れは呼ばれた順と中身を見られるので、Windows と同じ順に同じ大きさで呼ぶ。流れを呼ぶのは実行の側で、ここは答えから
//! 次の呼び出しを決めるだけである。規則は Windows 実機 (CI の windows-2025) で測った (docs/measured/windowscodecs.md の
//! 「ゲストの作った流れの PNG」)。

use sake_num::{Absent, OrAbsent};
use sake_save::Save;

use self::bitmap::{Bitmap, Head};
use self::jpeg::Jpeg;

pub mod bitmap;
pub mod exif;
pub mod gif;
#[cfg(test)]
mod fake;
#[cfg(test)]
mod measured;
pub mod jpeg;
pub mod lines;
pub mod markers;
pub mod metadata;
pub mod onload;
pub mod photoshop;
pub mod pixels;
pub mod scan;
pub mod sniffing;
pub mod xmp;
#[cfg(test)]
mod tests;

/// 流れから読めない形式 (WINCODEC_ERR_UNKNOWNIMAGEFORMAT)。見出しの読みの失敗もこれになる。
pub const UNKNOWN_FORMAT: u32 = 0x8898_2f07;
/// 読み手が見つからない (WINCODEC_ERR_COMPONENTNOTFOUND)。
pub const NO_COMPONENT: u32 = 0x8898_2f50;

/// PNG のシグネチャ。
const SIGNATURE: [u8; 8] = *b"\x89PNG\r\n\x1a\n";
/// 読み手の名乗りを調べる間に、流れを始まりへ戻す回数。
const PROBES: u32 = 15;
/// そのうち PNG の読み手の番 (0 から)。この回だけは失敗すると読み手が見つからない。
const PNG_PROBE: u32 = 5;
/// BMP の読み手の番。
const BMP_PROBE: u32 = 0;
/// JPEG の読み手の番。
const JPEG_PROBE: u32 = 4;
/// GIF の読み手の番。
const GIF_PROBE: u32 = 1;
/// GIF の名乗り。
const GIF: [&[u8]; 2] = [b"GIF87a", b"GIF89a"];
/// JPEG の名乗り。
const JPEG: &[u8] = b"\xff\xd8";
/// IHDR の中身の長さ。
const HEADER_DATA: usize = 13;
/// 索引の色の色の種類。
const INDEXED: u8 = 3;
/// PNG と BMP と JPEG のほかの、Windows の読み手が知っている名乗りの先頭 (GIF・TIFF・ICO)。
const OTHERS: [&[u8]; 4] = [b"GIF8", b"II*\0", b"MM\0*", b"\0\0\x01\0"];

/// デコーダーを作る前に流れへ尋ねる、二つのインターフェイスの一つ目 {C3933843-C24B-45A2-8298-B462F59DAAF2}。
const FIRST_ASKED: [u8; 16] = [0x43, 0x38, 0x93, 0xc3, 0x4b, 0xc2, 0xa2, 0x45, 0x82, 0x98, 0xb4, 0x62, 0xf5, 0x9d, 0xaa, 0xf2];
/// 二つ目 {3A55501A-BDCC-4E63-96BC-4DDB6F44CCDD}。
const SECOND_ASKED: [u8; 16] = [0x1a, 0x50, 0x55, 0x3a, 0xcc, 0xbd, 0x63, 0x4e, 0x96, 0xbc, 0x4d, 0xdb, 0x6f, 0x44, 0xcc, 0xdd];

/// 流れへの次の呼び出し。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Ask {
    /// QueryInterface(iid)。
    Query {
        /// 尋ねるインターフェイス。
        iid: [u8; 16],
    },
    /// AddRef。デコーダーの持つ参照。
    AddRef,
    /// Release。作れなかったので参照を返す。
    Release,
    /// Seek(0, STREAM_SEEK_CUR)。位置を受け取る。
    Here,
    /// Seek(at, STREAM_SEEK_SET)。位置の受け取り先は NULL。
    Back {
        /// 行き先。
        at: u64,
    },
    /// Seek(at, STREAM_SEEK_SET)。位置を受け取る。
    Go {
        /// 行き先。
        at: u64,
    },
    /// Read(len)。
    Read {
        /// 読む大きさ。
        len: u32,
    },
    /// Stat(STATFLAG_NONAME)。
    Stat,
}

/// 呼び出しの答え。
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Answer {
    /// 返った HRESULT。
    pub result: u32,
    /// Here なら位置、Stat なら大きさ。ほかの呼び出しでは使わない。
    pub value: u64,
    /// Read が書いたバイト。
    pub bytes: Vec<u8>,
}

/// 読んだ塊。
#[derive(Clone, Debug, PartialEq, Eq, Save)]
pub struct Chunk {
    /// 流れの中の、塊の位置。
    #[save(1)]
    pub at: u64,
    /// 長さと名前。
    #[save(2)]
    pub header: [u8; 8],
    /// 見出しの後の、読めたバイト (中身と CRC)。読まなければ空。
    #[save(3)]
    pub body: Vec<u8>,
}

/// 流れから読み終えた見出し。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Opened {
    /// 呼ばれたときの流れの位置。
    pub base: u64,
    /// Stat の答えた流れの大きさ。
    pub size: u64,
    /// 最初の IDAT より前の塊。PLTE の中身は索引の色のときだけ入る。
    pub chunks: Vec<Chunk>,
    /// 最初の IDAT の塊の見出し。
    pub pixels: [u8; 8],
    /// 最初の IDAT の塊の位置。
    pub at: u64,
}

impl Opened {
    /// 読んだ塊を並べた、画素の塊の見出しで終わる PNG。絵の見え方を決める塊が途中までしか読めていなければ、答えは測っていないので
    /// `None`。
    ///
    /// # 契約
    /// - 拒む: 中身が長さに満たない PLTE (索引の色)・tRNS・pHYs は `None` @test(sake_windowscodecs_core::incoming::tests::the_chunks_read_make_a_file)
    /// - 後: シグネチャ、各塊の長さと名前と中身と CRC (足りない分は 0)、画素の塊の長さと名前 @test(sake_windowscodecs_core::incoming::tests::the_chunks_read_make_a_file)
    #[must_use]
    pub fn file(&self) -> Option<Vec<u8>> {
        let mut file = SIGNATURE.to_vec();
        for chunk in &self.chunks {
            let [a, b, c, d, e, f, g, h] = chunk.header;
            let kind = [e, f, g, h];
            let data = usize::try_from(u32::from_be_bytes([a, b, c, d])).ok()?;
            // 索引でない色の PLTE は読まないので、並べない。
            if kind == *b"PLTE" && chunk.body.is_empty() {
                continue;
            }
            if matches!(&kind, b"PLTE" | b"tRNS" | b"pHYs") && chunk.body.len() < data {
                return None;
            }
            let whole = data.checked_add(4)?;
            file.extend_from_slice(&chunk.header);
            file.extend(chunk.body.iter().take(whole));
            file.resize(file.len().checked_add(whole.saturating_sub(chunk.body.len()))?, 0);
        }
        file.extend_from_slice(&self.pixels);
        Some(file)
    }
}

/// 次にすること。
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Next {
    /// 流れを呼ぶ。
    Ask(Ask),
    /// 読み終えた。
    Opened(Opened),
    /// BMP の見出しを読み終えた。
    Bitmap(Bitmap),
    /// JPEG の見出しを読み終えた。
    Jpeg(Jpeg),
    /// GIF を最初の絵まで読み終えた。
    Gif {
        /// 呼ばれたときの流れの位置。
        base: u64,
        /// 読み終えた最初の絵。
        found: gif::Found,
    },
    /// この HRESULT で断る。流れの位置はもう扱わない。
    Refused(u32),
    /// 流れが知らないインターフェイスに答えた。Windows は表の先の方法を呼んで落ちる。
    Accepted,
    /// ほかの形式か短すぎる名乗り。Windows の呼び順は、この形では測っていない。
    Unmeasured,
}

/// 直前の呼び出し。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
enum Stage {
    /// 始まりの位置を聞いた。
    #[save(1)]
    Base,
    /// 名乗りを読んだ。
    #[save(2)]
    Sniff,
    /// 読み手を調べるために戻した。
    #[save(3)]
    Probe(#[save(1)] u32),
    /// 調べ終えて位置を聞いた。
    #[save(4)]
    Probed,
    /// 始まりへ戻した。
    #[save(5)]
    Rewound,
    /// もう一度位置を聞いた。
    #[save(6)]
    Placed,
    /// 大きさを聞いた。
    #[save(7)]
    Measured,
    /// シグネチャの位置へ移った。
    #[save(8)]
    AtSignature,
    /// シグネチャを読んだ。
    #[save(9)]
    Signature,
    /// 塊の見出しの位置へ移った。
    #[save(10)]
    AtHeader,
    /// 塊の見出しを読んだ。
    #[save(11)]
    Header,
    /// 塊の中身の位置へ移った。
    #[save(12)]
    AtData,
    /// 塊の中身を読んだ。
    #[save(13)]
    Data,
    /// PLTE の位置へ移った。
    #[save(14)]
    AtPalette {
        /// PLTE の塊の位置。
        #[save(1)]
        at: u64,
        /// 中身の長さ。
        #[save(2)]
        len: u32,
    },
    /// PLTE を読んだ。
    #[save(15)]
    Palette(#[save(1)] u64),
    /// 断る前に始まりへ戻した。
    #[save(16)]
    Leaving(#[save(1)] u32),
    /// シグネチャの位置へもう一度移った。
    #[save(17)]
    AtRecheck,
    /// シグネチャをもう一度読んだ。
    #[save(18)]
    Recheck,
    /// 一つ目のインターフェイスを尋ねた。
    #[save(19)]
    First,
    /// 参照を増やした。
    #[save(20)]
    Held,
    /// 二つ目のインターフェイスを尋ねた。
    #[save(21)]
    Second,
    /// 一つ目をもう一度尋ねた。
    #[save(22)]
    Again,
    /// 断る前に参照を返した。
    #[save(23)]
    Releasing(#[save(1)] u32),
    /// BMP の先頭へ移った。
    #[save(24)]
    AtBitmap,
    /// BMP のファイルの見出しを読んだ。
    #[save(25)]
    BitmapFile,
    /// BMP の見出しの長さを読んだ。
    #[save(26)]
    BitmapSize,
    /// BMP の見出しの残りを読んだ。
    #[save(27)]
    BitmapHeader,
    /// BMP の流れの大きさを聞いた。
    #[save(28)]
    BitmapMeasured,
    /// BMP のパレットかビットの欄を読んだ。
    #[save(29)]
    BitmapPalette(#[save(1)] u32),
    /// JPEG の流れの大きさを聞いた。
    #[save(30)]
    JpegMeasured,
    /// JPEG の流れの位置を聞いた。
    #[save(31)]
    JpegPlaced,
    /// JPEG の見出しを読み足した。
    #[save(32)]
    JpegHeader,
    /// GIF の塊をたどっている。
    #[save(33)]
    Gif,
}

/// デコーダーを作る途中。
#[derive(Clone, Debug, PartialEq, Eq, Save)]
pub struct Opening {
    /// 直前の呼び出し。
    #[save(1)]
    stage: Stage,
    /// 名乗りを読む大きさ。
    #[save(2)]
    sniff: u32,
    /// 始まりの位置。
    #[save(3)]
    base: u64,
    /// PNG の読み手の番の戻しが失敗した。
    #[save(4)]
    unmatched: bool,
    /// 流れの大きさ。
    #[save(5)]
    size: u64,
    /// 塊の見出しの置き場。短い読みは前の中身の先頭だけを書き換える。
    #[save(6)]
    header: [u8; 8],
    /// 今の塊の位置。
    #[save(7)]
    at: u64,
    /// 読んだ塊。
    #[save(8)]
    chunks: Vec<Chunk>,
    /// IHDR の色の種類。中身が読めなければ無い。
    #[save(9)]
    color: Option<u8>,
    /// PLTE の塊の位置と中身の長さ。
    #[save(10)]
    palette: Option<(u64, u32)>,
    /// 最初の IDAT の見出しと位置。索引の色で PLTE がまだ無いときだけ持って、後ろの塊を読み進める。
    #[save(11)]
    pixels: Option<([u8; 8], u64)>,
    /// 名乗りが BMP か。
    #[save(12, absent = false)]
    bitmapped: bool,
    /// 読んでいる BMP の見出し。
    #[save(13, absent = Head::default())]
    head: Head,
    /// 名乗りが JPEG か。
    #[save(14, absent = false)]
    photographic: bool,
    /// 名乗りが GIF か。
    #[save(15, absent = false)]
    animated: bool,
    /// GIF の塊をたどる途中。
    #[save(16, absent = None)]
    walk: Option<gif::Walk>,
}

impl Opening {
    /// 読み始め。`sniff` は名乗りを読む大きさ。
    ///
    /// # 契約
    /// - 後: 最初の呼び出しはインターフェイスを尋ねる @test(sake_windowscodecs_core::incoming::tests::a_plain_file_is_read_in_the_order_of_windows)
    #[must_use]
    pub const fn new(sniff: u32) -> (Self, Ask) {
        let opening = Self { stage: Stage::First, sniff, base: 0, unmatched: false, size: 0, header: SIGNATURE, at: 0, chunks: Vec::new(), color: None, palette: None, pixels: None, bitmapped: false, head: Head { bytes: Vec::new(), broken: false }, photographic: false, animated: false, walk: None };
        (opening, Ask::Query { iid: FIRST_ASKED })
    }

    /// 名乗りが GIF で、GIF の読み手を作った。
    ///
    /// # 契約
    /// - 後: GIF の名乗りの後だけ真 @test(sake_windowscodecs_core::incoming::tests::an_animation_is_walked_to_its_first_picture)
    #[must_use]
    pub const fn made_gif_reader(&self) -> bool {
        self.animated
    }

    /// 直前の呼び出しの答え `answer` を受けて、次にすることを返す。
    ///
    /// # 契約
    /// - 後: 次の呼び出しか、結果 @test(sake_windowscodecs_core::incoming::tests::a_plain_file_is_read_in_the_order_of_windows) @test(sake_windowscodecs_core::incoming::tests::failures_and_short_reads_follow_windows)
    pub fn step(&mut self, answer: &Answer) -> Next {
        let failed = answer.result & 0x8000_0000 != 0;
        match self.stage {
            Stage::First | Stage::Second | Stage::Again if !failed => Next::Accepted,
            Stage::First => self.ask(Stage::Held, Ask::AddRef),
            Stage::Held => self.ask(Stage::Second, Ask::Query { iid: SECOND_ASKED }),
            Stage::Second => self.ask(Stage::Again, Ask::Query { iid: FIRST_ASKED }),
            Stage::Again => self.ask(Stage::Base, Ask::Here),
            Stage::Base | Stage::Sniff | Stage::Probed | Stage::Rewound | Stage::Placed if failed => self.refuse(answer.result),
            Stage::Base => {
                self.base = answer.value;
                self.ask(Stage::Sniff, Ask::Read { len: self.sniff })
            }
            Stage::Sniff => self.sniffed(&answer.bytes),
            Stage::Probe(number) => self.probed(number, failed, answer.result),
            Stage::Gif => self.animation(answer),
            Stage::Probed if self.unmatched => self.refuse(NO_COMPONENT),
            Stage::Probed => self.ask(Stage::Rewound, Ask::Back { at: self.base }),
            Stage::Rewound => self.ask(Stage::Placed, Ask::Here),
            Stage::Placed if self.bitmapped => self.ask(Stage::AtBitmap, Ask::Go { at: 0 }),
            Stage::Placed if self.photographic => self.ask(Stage::JpegMeasured, Ask::Stat),
            Stage::Placed if self.animated => {
                let (walk, ask) = gif::Walk::new();
                self.walk = Some(walk);
                self.ask(Stage::Gif, ask)
            }
            Stage::Placed => self.ask(Stage::Measured, Ask::Stat),
            Stage::JpegMeasured | Stage::JpegPlaced | Stage::JpegHeader => self.jpeg(answer),
            Stage::AtBitmap | Stage::BitmapFile | Stage::BitmapSize | Stage::BitmapHeader | Stage::BitmapMeasured | Stage::BitmapPalette(_) => self.bitmap(answer),
            Stage::Measured | Stage::AtSignature | Stage::Signature | Stage::AtPalette { .. } | Stage::Palette(_) if failed => self.leave(answer.result),
            Stage::Measured => {
                self.size = answer.value;
                // 始まりの位置がどこでも、PNG は流れの先頭から読む。
                self.ask(Stage::AtSignature, Ask::Go { at: 0 })
            }
            Stage::AtSignature => self.ask(Stage::Signature, Ask::Read { len: 8 }),
            Stage::Signature if answer.bytes.len() < SIGNATURE.len() => self.leave(UNKNOWN_FORMAT),
            // 8 バイト読めて PNG でなければ、もう一度読んでから断る。
            Stage::Signature if answer.bytes != SIGNATURE => self.ask(Stage::AtRecheck, Ask::Go { at: 0 }),
            Stage::Signature => self.walk(8),
            Stage::AtRecheck | Stage::Recheck | Stage::AtHeader | Stage::Header if failed => self.leave(UNKNOWN_FORMAT),
            Stage::AtRecheck => self.ask(Stage::Recheck, Ask::Read { len: 8 }),
            Stage::Recheck => self.leave(UNKNOWN_FORMAT),
            Stage::AtHeader => self.ask(Stage::Header, Ask::Read { len: 8 }),
            Stage::Header => self.headed(&answer.bytes),
            Stage::AtData | Stage::Data if failed && self.kind() == *b"IHDR" => self.leave(UNKNOWN_FORMAT),
            // 補助の塊の中身は、移れなくても読めなくてもそのまま次の塊へ進む。
            Stage::AtData if failed => self.walk(self.after()),
            Stage::AtData => self.ask(Stage::Data, Ask::Read { len: self.length().saturating_add(4) }),
            Stage::Data => self.filled(if failed { &[] } else { &answer.bytes }),
            Stage::AtPalette { at, len } => self.ask(Stage::Palette(at), Ask::Read { len: len.saturating_add(12) }),
            Stage::Palette(at) => {
                if let Some(chunk) = self.chunks.iter_mut().find(|chunk| chunk.at == at) {
                    chunk.body = answer.bytes.iter().skip(8).copied().collect();
                }
                self.opened()
            }
            Stage::Leaving(result) => self.refuse(result),
            Stage::Releasing(result) => Next::Refused(result),
        }
    }

    /// 読み終えたファイルが読めなかったので、始まりへ戻して参照を返してから `result` で断る。
    ///
    /// # 契約
    /// - 後: 戻しの呼び出し @test(sake_windowscodecs_core::incoming::tests::an_unreadable_file_is_given_back)
    pub const fn give_up(&mut self, result: u32) -> Next {
        self.leave(result)
    }

    /// 次の呼び出しを出して、`stage` で待つ。
    ///
    /// # 契約
    /// - 後: 呼び出し @test(sake_windowscodecs_core::incoming::tests::a_plain_file_is_read_in_the_order_of_windows)
    const fn ask(&mut self, stage: Stage, ask: Ask) -> Next {
        self.stage = stage;
        Next::Ask(ask)
    }

    /// 始まりへ戻してから `result` で断る。
    ///
    /// # 契約
    /// - 後: 戻しの呼び出し @test(sake_windowscodecs_core::incoming::tests::failures_and_short_reads_follow_windows)
    const fn leave(&mut self, result: u32) -> Next {
        self.ask(Stage::Leaving(result), Ask::Back { at: self.base })
    }

    /// 参照を返してから `result` で断る。
    ///
    /// # 契約
    /// - 後: Release の呼び出し @test(sake_windowscodecs_core::incoming::tests::failures_and_short_reads_follow_windows)
    const fn refuse(&mut self, result: u32) -> Next {
        self.ask(Stage::Releasing(result), Ask::Release)
    }

    /// 名乗りを読んだ後。PNG でもほかの形式でもない中身は、読み手を調べた後で読み手が見つからない。
    ///
    /// # 契約
    /// - 拒む: 頼んだ大きさより 2 バイト以上短い読みと、ほかの形式の名乗りは `Unmeasured` @test(sake_windowscodecs_core::incoming::tests::the_sniff_is_told_apart)
    /// - 後: 読み手を調べる最初の戻し @test(sake_windowscodecs_core::incoming::tests::the_sniff_is_told_apart)
    fn sniffed(&mut self, bytes: &[u8]) -> Next {
        let short = match u64::try_from(bytes.len()) {
            Ok(read) => read.saturating_add(1) < u64::from(self.sniff),
            Err(core::num::TryFromIntError { .. }) => false,
        };
        self.animated = GIF.iter().any(|magic| bytes.starts_with(magic));
        if short || (!self.animated && OTHERS.iter().any(|magic| bytes.starts_with(magic))) {
            return Next::Unmeasured;
        }
        self.bitmapped = bytes.starts_with(b"BM");
        self.photographic = bytes.starts_with(JPEG);
        self.unmatched = !(self.bitmapped || self.photographic || self.animated || bytes.starts_with(&SIGNATURE));
        self.ask(Stage::Probe(0), Ask::Back { at: self.base })
    }

    /// 読み手を調べる `number` 番目の戻しの後。
    ///
    /// # 契約
    /// - 後: 次の戻しか、位置の問い合わせ。最後の戻しの失敗はそのまま断る @test(sake_windowscodecs_core::incoming::tests::failures_and_short_reads_follow_windows)
    const fn probed(&mut self, number: u32, failed: bool, result: u32) -> Next {
        let next = number.saturating_add(1);
        if failed && next >= PROBES {
            return self.refuse(result);
        }
        let own = if self.bitmapped {
            BMP_PROBE
        } else if self.photographic {
            JPEG_PROBE
        } else if self.animated {
            GIF_PROBE
        } else {
            PNG_PROBE
        };
        self.unmatched |= failed && number == own;
        if next < PROBES { self.ask(Stage::Probe(next), Ask::Back { at: self.base }) } else { self.ask(Stage::Probed, Ask::Here) }
    }

    /// GIF の塊をたどる呼び出しの答えの後。
    ///
    /// # 契約
    /// - 後: 次の呼び出し、最初の絵、流れを返してからの断りのどれか @test(sake_windowscodecs_core::incoming::tests::an_animation_is_walked_to_its_first_picture)
    fn animation(&mut self, answer: &Answer) -> Next {
        let Some(walk) = self.walk.as_mut() else { return Next::Unmeasured };
        match walk.step(answer) {
            gif::Step::Ask(ask) => self.ask(Stage::Gif, ask),
            gif::Step::Found(found) => Next::Gif { base: self.base, found },
            gif::Step::Failed(result) => self.leave(result),
            gif::Step::Ended | gif::Step::Unmeasured => Next::Unmeasured,
        }
    }

    /// 位置 `at` の塊へ進む。見出しと CRC が流れに収まらなければ断る。
    ///
    /// # 契約
    /// - 後: 見出しの位置への移動か、断り @test(sake_windowscodecs_core::incoming::tests::broken_chunk_lists_are_refused)
    const fn walk(&mut self, at: u64) -> Next {
        if at.saturating_add(12) > self.size {
            return self.leave(UNKNOWN_FORMAT);
        }
        self.at = at;
        self.ask(Stage::AtHeader, Ask::Go { at })
    }

    /// 塊の見出しを読んだ後。
    ///
    /// # 契約
    /// - 後: 中身への移動、次の塊、結果のどれか @test(sake_windowscodecs_core::incoming::tests::broken_chunk_lists_are_refused)
    fn headed(&mut self, bytes: &[u8]) -> Next {
        for (held, byte) in self.header.iter_mut().zip(bytes) {
            *held = *byte;
        }
        let kind = self.kind();
        if kind == *b"IDAT" {
            // 画素の後で PLTE を探している間の IDAT は、見出しだけで飛ばす。
            return if self.pixels.is_some() { self.walk(self.after()) } else { self.pixels() };
        }
        if kind == *b"IEND" || self.after() > self.size {
            return self.leave(UNKNOWN_FORMAT);
        }
        self.chunks.push(Chunk { at: self.at, header: self.header, body: Vec::new() });
        if kind == *b"PLTE" && self.pixels.is_some() {
            let (at, len) = (self.at, self.length());
            return self.ask(Stage::AtPalette { at, len }, Ask::Go { at });
        }
        if kind == *b"PLTE" {
            self.palette = Some((self.at, self.length()));
            return self.walk(self.after());
        }
        self.ask(Stage::AtData, Ask::Go { at: self.at.saturating_add(8) })
    }

    /// 塊の中身と CRC を読んだ後。IHDR は 1 バイトも読めないときは進み、途中までしか読めなければ断る。
    ///
    /// # 契約
    /// - 後: 次の塊か、断り @test(sake_windowscodecs_core::incoming::tests::failures_and_short_reads_follow_windows)
    fn filled(&mut self, bytes: &[u8]) -> Next {
        if self.kind() == *b"IHDR" {
            if !bytes.is_empty() && bytes.len() < HEADER_DATA {
                return self.leave(UNKNOWN_FORMAT);
            }
            self.color = bytes.get(9).copied();
        }
        if let Some(chunk) = self.chunks.last_mut() {
            chunk.body = bytes.to_vec();
        }
        self.walk(self.after())
    }

    /// 最初の IDAT に着いた後。索引の色は、ここで PLTE の塊を丸ごと読む。PLTE がまだ無ければ、後ろの塊を読み進めて探す。
    ///
    /// # 契約
    /// - 拒む: IHDR の中身を読めていないのに PLTE があれば `UNKNOWN_FORMAT` @test(sake_windowscodecs_core::incoming::tests::the_chunks_read_make_a_file)
    /// - 後: PLTE への移動か、結果 @test(sake_windowscodecs_core::incoming::tests::a_palette_is_read_after_the_pixels_are_found)
    fn pixels(&mut self) -> Next {
        match (self.palette, self.color) {
            (Some(_), None) => self.leave(UNKNOWN_FORMAT),
            (Some((at, len)), Some(INDEXED)) => self.ask(Stage::AtPalette { at, len }, Ask::Go { at }),
            (None, Some(INDEXED)) => {
                self.pixels = Some((self.header, self.at));
                self.walk(self.after())
            }
            (Some(_) | None, _) => self.opened(),
        }
    }

    /// 読んだもの。
    ///
    /// # 契約
    /// - 後: 読んだ塊と IDAT の見出し @test(sake_windowscodecs_core::incoming::tests::a_palette_is_read_after_the_pixels_are_found)
    fn opened(&mut self) -> Next {
        let (pixels, at) = self.pixels.absent(Absent::Unset, (self.header, self.at));
        Next::Opened(Opened { base: self.base, size: self.size, chunks: core::mem::take(&mut self.chunks), pixels, at })
    }

    /// 今の見出しの塊の中身の長さ。
    ///
    /// # 契約
    /// - 後: 見出しの先頭の 4 バイト @test(sake_windowscodecs_core::incoming::tests::broken_chunk_lists_are_refused)
    const fn length(&self) -> u32 {
        let [a, b, c, d, _, _, _, _] = self.header;
        u32::from_be_bytes([a, b, c, d])
    }

    /// 今の見出しの塊の名前。
    ///
    /// # 契約
    /// - 後: 見出しの後の 4 バイト @test(sake_windowscodecs_core::incoming::tests::broken_chunk_lists_are_refused)
    const fn kind(&self) -> [u8; 4] {
        let [_, _, _, _, a, b, c, d] = self.header;
        [a, b, c, d]
    }

    /// 次の塊の位置。
    ///
    /// # 契約
    /// - 後: 今の塊の見出し・中身・CRC の次 @test(sake_windowscodecs_core::incoming::tests::broken_chunk_lists_are_refused)
    fn after(&self) -> u64 {
        self.at.saturating_add(12).saturating_add(u64::from(self.length()))
    }
}
