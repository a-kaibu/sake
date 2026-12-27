//! メタデータの塊の種類ごとの、読みの項目と中身の調べ。

use sake_save::Save;

use super::*;

/// たどって見つけた、メタデータを読む塊。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct Block {
    /// 名前。
    #[save(1)]
    pub name: [u8; 4],
    /// 塊の位置。
    #[save(2)]
    pub at: u64,
    /// 中身の長さ。
    #[save(3)]
    pub len: u32,
}

impl Block {
    /// この塊の `index` 番目の読み。
    ///
    /// # 契約
    /// - 後: 塊の種類ごとの読みの並び @test(sake_windowscodecs_core::incoming::metadata::tests::each_kind_is_read_in_its_own_way)
    pub(super) fn piece(self, index: u32, colour: u8) -> Piece {
        if index == 0 {
            return Piece::Take(0, self.len.saturating_add(8).min(FIRST));
        }
        let data: &[u32] = match &self.name {
            b"tEXt" | b"iTXt" | b"iCCP" => return split(index, &[self.len]),
            b"gAMA" => fixed(self.len == 4, &[4]),
            b"cHRM" => fixed(self.len == 32, &[4; 8]),
            b"sRGB" => fixed(self.len == 1, &[1]),
            b"tIME" => fixed(self.len == 7, &[2, 1, 1, 1, 1, 1]),
            b"bKGD" if colour == 2 => {
                let fields: &[u32] = match self.len {
                    6 => &[2, 2, 2],
                    1 => &[1],
                    2 => &[2],
                    _ => &[],
                };
                return split(index, fields);
            }
            b"bKGD" | b"hIST" => return Piece::Unmeasured,
            _ if index == 1 => return Piece::Take(0, self.len.saturating_add(8)),
            _ => return Piece::End,
        };
        if data.is_empty() {
            // 長さの違う塊は、長さを読み直すだけ。
            return if index == 1 { Piece::Take(0, 4) } else { Piece::End };
        }
        split(index, data)
    }

    /// どの呼び出しの失敗も作成を失敗させる塊か。ほかの塊は初めの読みの後の失敗を、その塊を読むのをやめて無視する。
    ///
    /// # 契約
    /// - 後: tEXt と、読み手の決まっていない塊なら真 @test(sake_windowscodecs_core::incoming::metadata::tests::failures_follow_the_kind)
    pub(super) const fn strict(self) -> bool {
        !matches!(&self.name, b"iTXt" | b"iCCP" | b"gAMA" | b"cHRM" | b"sRGB" | b"tIME" | b"bKGD")
    }

    /// 読んだ中身 `data` で、作成が続けられるか。
    ///
    /// # 契約
    /// - 拒む: 区切りの無い tEXt は E_INVALIDARG、区切りの欠けた iTXt と iCCP、縮めた iTXt は測っていない @test(sake_windowscodecs_core::incoming::metadata::tests::broken_text_stops)
    pub(super) fn checked(self, data: &[u8]) -> Checked {
        let mut parts = data.splitn(2, |&byte| byte == 0);
        let (_, rest) = (parts.next(), parts.next());
        match (&self.name, rest) {
            (b"tEXt", None) => Checked::Refused(E_INVALIDARG),
            (b"iCCP", Some([0, ..])) => Checked::Fine,
            // 縮めない印の後に、言語と訳した言葉の区切りがある。
            (b"iTXt", Some(flags)) if flags.starts_with(&[0, 0]) && flags.iter().skip(2).filter(|&&byte| byte == 0).count() >= 2 => Checked::Fine,
            (b"iCCP" | b"iTXt", _) => Checked::Unmeasured,
            _ => Checked::Fine,
        }
    }
}

/// 長さと名前の後に、中身を `fields` の大きさで順に読むときの `index` 番目 (1 から) の読み。
///
/// # 契約
/// - 後: 長さ、名前、中身の順で、並びの後は `End` @test(sake_windowscodecs_core::incoming::metadata::tests::each_kind_is_read_in_its_own_way)
pub(super) fn split(index: u32, fields: &[u32]) -> Piece {
    match index {
        1 => Piece::Take(0, 4),
        2 => Piece::Take(4, 4),
        _ => {
            let Some(skip) = index.checked_sub(3).and_then(|skip| usize::try_from(skip).ok()) else { return Piece::End };
            let Some(&len) = fields.get(skip) else { return Piece::End };
            let before = fields.iter().take(skip).fold(8_u32, |sum, &field| sum.saturating_add(field));
            Piece::Take(before, len)
        }
    }
}

/// 決まった長さの塊なら中身の読みの並び `fields`、長さが違えば空。
///
/// # 契約
/// - 後: `fits` なら `fields`、ほかは空 @test(sake_windowscodecs_core::incoming::metadata::tests::each_kind_is_read_in_its_own_way)
pub(super) const fn fixed(fits: bool, fields: &'static [u32]) -> &'static [u32] {
    if fits { fields } else { &[] }
}

/// 塊の一つの読み。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Piece {
    /// 塊の中の位置と大きさ。
    Take(u32, u32),
    /// 読み終えた。
    End,
    /// 読み方を測っていない。
    Unmeasured,
}

/// 読んだ中身の調べ。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub(super) enum Checked {
    /// 続ける。
    #[save(1)]
    Fine,
    /// この HRESULT で作成を失敗させる。
    #[save(2)]
    Refused(#[save(1)] u32),
    /// Windows の答えを測っていない。
    #[save(3)]
    Unmeasured,
}
