//! デコーダーを作る途中の状態と、直前の呼び出しごとの分かれ道。

mod chunks;
mod sniff;
mod stage;

use sake_save::Save;

use super::*;
pub(super) use stage::Stage;
use super::bitmap::Head;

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

/// デコーダーを作る途中。
#[derive(Clone, Debug, PartialEq, Eq, Save)]
pub struct Opening {
    /// 直前の呼び出し。
    #[save(1)]
    pub(super) stage: Stage,
    /// 名乗りを読む大きさ。
    #[save(2)]
    pub(super) sniff: u32,
    /// 始まりの位置。
    #[save(3)]
    pub(super) base: u64,
    /// PNG の読み手の番の戻しが失敗した。
    #[save(4)]
    pub(super) unmatched: bool,
    /// 流れの大きさ。
    #[save(5)]
    pub(super) size: u64,
    /// 塊の見出しの置き場。短い読みは前の中身の先頭だけを書き換える。
    #[save(6)]
    pub(super) header: [u8; 8],
    /// 今の塊の位置。
    #[save(7)]
    pub(super) at: u64,
    /// 読んだ塊。
    #[save(8)]
    pub(super) chunks: Vec<Chunk>,
    /// IHDR の色の種類。中身が読めなければ無い。
    #[save(9)]
    pub(super) color: Option<u8>,
    /// PLTE の塊の位置と中身の長さ。
    #[save(10)]
    pub(super) palette: Option<(u64, u32)>,
    /// 最初の IDAT の見出しと位置。索引の色で PLTE がまだ無いときだけ持って、後ろの塊を読み進める。
    #[save(11)]
    pub(super) pixels: Option<([u8; 8], u64)>,
    /// 名乗りが BMP か。
    #[save(12, absent = false)]
    pub(super) bitmapped: bool,
    /// 読んでいる BMP の見出し。
    #[save(13, absent = Head::default())]
    pub(super) head: Head,
    /// 名乗りが JPEG か。
    #[save(14, absent = false)]
    pub(super) photographic: bool,
    /// 名乗りが GIF か。
    #[save(15, absent = false)]
    pub(super) animated: bool,
    /// GIF の塊をたどる途中。
    #[save(16, absent = None)]
    pub(super) walk: Option<gif::Walk>,
    /// WICDecodeMetadataCacheOnLoad。
    #[save(17, absent = false)]
    pub(super) eager: bool,
}

impl Opening {
    /// 読み始め。`sniff` は名乗りを読む大きさ。
    ///
    /// # 契約
    /// - 後: 最初の呼び出しはインターフェイスを尋ねる @test(sake_windowscodecs_core::incoming::tests::a_plain_file_is_read_in_the_order_of_windows)
    #[must_use]
    pub const fn new(sniff: u32) -> (Self, Ask) {
        let opening = Self { stage: Stage::First, sniff, base: 0, unmatched: false, size: 0, header: SIGNATURE, at: 0, chunks: Vec::new(), color: None, palette: None, pixels: None, bitmapped: false, head: Head { bytes: Vec::new(), broken: false }, photographic: false, animated: false, walk: None, eager: false };
        (opening, Ask::Query { iid: FIRST_ASKED })
    }

    /// WICDecodeMetadataCacheOnLoad で作る。GIF は作成で全部の塊を読む。
    ///
    /// # 契約
    /// - 後: 作成で全部の塊を読む @test(sake_windowscodecs_core::incoming::gif::loading::tests::the_order_matches_windows)
    pub const fn load_eagerly(&mut self) {
        self.eager = true;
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
                let (walk, ask) = if self.eager { gif::Walk::loading() } else { gif::Walk::new() };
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
    pub(super) const fn ask(&mut self, stage: Stage, ask: Ask) -> Next {
        self.stage = stage;
        Next::Ask(ask)
    }

    /// 始まりへ戻してから `result` で断る。
    ///
    /// # 契約
    /// - 後: 戻しの呼び出し @test(sake_windowscodecs_core::incoming::tests::failures_and_short_reads_follow_windows)
    pub(super) const fn leave(&mut self, result: u32) -> Next {
        self.ask(Stage::Leaving(result), Ask::Back { at: self.base })
    }

    /// 参照を返してから `result` で断る。
    ///
    /// # 契約
    /// - 後: Release の呼び出し @test(sake_windowscodecs_core::incoming::tests::failures_and_short_reads_follow_windows)
    pub(super) const fn refuse(&mut self, result: u32) -> Next {
        self.ask(Stage::Releasing(result), Ask::Release)
    }
}
