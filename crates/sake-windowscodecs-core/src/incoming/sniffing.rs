//! ゲストの流れの名乗りを読む大きさ。
//!
//! Windows は、メタデータの塊の読み手をプロセスで一度でも作ると、次に流れから作るデコーダーの名乗りを 24 バイトでなく 33 バイト
//! 読む (docs/measured/windowscodecs.md の「ゲストの作った流れの PNG」)。

use sake_save::Save;

#[cfg(test)]
mod tests;

/// PNG のシグネチャ。
const SIGNATURE: &[u8] = b"\x89PNG\r\n\x1a\n";

/// 名乗りを読む大きさを決める、プロセスでのこれまで。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Save)]
pub enum Sniffing {
    /// 塊の読み手をまだ作っていない。
    #[default]
    #[save(1)]
    Short,
    /// 塊の読み手を作った。
    #[save(2)]
    Long,
    /// 作ったかどうかを測っていない使い方をした。
    #[save(3)]
    Unsure,
}

impl Sniffing {
    /// 名乗りを読む大きさ。測っていなければ無い。
    ///
    /// # 契約
    /// - 後: 24 か 33、`Unsure` は `None` @test(sake_windowscodecs_core::incoming::sniffing::tests::the_length_follows_the_readers)
    ///
    /// 篩型で絞らない: 列挙の値だけ
    #[must_use]
    pub const fn sniffed(self) -> Option<u32> {
        match self {
            Sniffing::Short => Some(24),
            Sniffing::Long => Some(33),
            Sniffing::Unsure => None,
        }
    }

    /// 塊の読み手を作った後。
    ///
    /// # 契約
    /// - 後: `Long` @test(sake_windowscodecs_core::incoming::sniffing::tests::the_length_follows_the_readers)
    ///
    /// 篩型で絞らない: 列挙の値だけ
    #[must_use]
    pub const fn read(self) -> Self {
        Sniffing::Long
    }

    /// windowscodecs が降りた後。読み手を作った跡が残るかは測っていない。
    ///
    /// # 契約
    /// - 後: `Short` のほかは `Unsure` @test(sake_windowscodecs_core::incoming::sniffing::tests::the_length_follows_the_readers)
    ///
    /// 篩型で絞らない: 列挙の値だけ
    #[must_use]
    pub const fn unloaded(self) -> Self {
        match self {
            Sniffing::Short => Sniffing::Short,
            Sniffing::Long | Sniffing::Unsure => Sniffing::Unsure,
        }
    }

    /// ゲームの流れの PNG の、名前が `names` のメタデータの塊を WICDecodeMetadataCacheOnLoad で読んだ後。
    ///
    /// # 契約
    /// - 後: tEXt か iTXt があれば `Long`、ほかの塊があれば `Unsure` (すでに `Long` なら `Long`)、無ければそのまま @test(sake_windowscodecs_core::incoming::sniffing::tests::reading_blocks_follows_the_measured_cases)
    ///
    /// 篩型で絞らない: 名前はどの値でも
    #[must_use]
    pub fn listed(self, mut names: impl Iterator<Item = [u8; 4]> + Clone) -> Self {
        if names.clone().any(|name| name == *b"tEXt" || name == *b"iTXt") {
            Sniffing::Long
        } else if names.next().is_some() && self != Sniffing::Long {
            Sniffing::Unsure
        } else {
            self
        }
    }

    /// 中身 `file` を WICDecodeMetadataCacheOnLoad で読んだ後。塊を持たない PNG と BMP は読み手を作らず、GIF と tEXt を持つ PNG は作る。
    ///
    /// # 契約
    /// - 後: 測った作りはその答え、ほかは `Unsure` (すでに `Long` なら `Long`) @test(sake_windowscodecs_core::incoming::sniffing::tests::loading_a_file_follows_the_measured_cases)
    ///
    /// 篩型で絞らない: 中身はどのバイト列でも (見分けるだけ)
    #[must_use]
    pub fn loaded(self, file: &[u8]) -> Self {
        let after = if file.starts_with(b"BM") {
            Sniffing::Short
        } else if file.starts_with(b"GIF8") {
            Sniffing::Long
        } else if let Some(chunks) = file.strip_prefix(SIGNATURE) {
            of_png(chunks)
        } else {
            Sniffing::Unsure
        };
        match (self, after) {
            (Sniffing::Long, _) | (_, Sniffing::Long) => Sniffing::Long,
            (Sniffing::Short, Sniffing::Short) => Sniffing::Short,
            (Sniffing::Unsure, _) | (_, Sniffing::Unsure) => Sniffing::Unsure,
        }
    }
}

/// シグネチャの後の塊の並びの PNG を OnLoad で読んだとき。
///
/// # 契約
/// - 後: tEXt があれば `Long`、絵に要る塊だけなら `Short`、ほかは `Unsure` @test(sake_windowscodecs_core::incoming::sniffing::tests::loading_a_file_follows_the_measured_cases)
///
/// 篩型で絞らない: 中身はどのバイト列でも (見分けるだけ)
fn of_png(mut chunks: &[u8]) -> Sniffing {
    let mut plain = true;
    while let Some((header, rest)) = chunks.split_first_chunk::<8>() {
        let [a, b, c, d, e, f, g, h] = *header;
        match &[e, f, g, h] {
            b"tEXt" => return Sniffing::Long,
            b"IHDR" | b"PLTE" | b"IDAT" | b"IEND" => {}
            _ => plain = false,
        }
        let Ok(length) = usize::try_from(u32::from_be_bytes([a, b, c, d])) else { return Sniffing::Unsure };
        let Some(next) = length.checked_add(4).and_then(|whole| rest.get(whole..)) else { return Sniffing::Unsure };
        chunks = next;
    }
    if plain { Sniffing::Short } else { Sniffing::Unsure }
}
