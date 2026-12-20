//! OpenType の EBLC/EBDT 表: フォントに埋め込まれたビットマップの打ち込み (strike) の読み出し。
//! MS ゴシックなどの東アジアのフォントは小さい大きさの画素を 1 ビットのビットマップで持ち、
//! 実機の GDI はアウトラインの代わりにこれを描く。形式は OpenType の仕様 (Microsoft Learn) に従う:
//! 索引は indexSubTable の形式 1・2・3・4・5、画像は EBDT の形式 1・2・5・6・7を読む。

use super::ttf::Reader;

/// 打ち込みの一覧と生の表。
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Bitmaps {
    /// EBLC 表のバイト列。
    eblc: Vec<u8>,
    /// EBDT 表のバイト列。
    ebdt: Vec<u8>,
    /// 打ち込みごとの索引の情報。
    strikes: Vec<Strike>,
}

/// 打ち込み一つの索引の情報。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
struct Strike {
    /// ppemX (升目のピクセル)。
    ppem: u8,
    /// カバレッジの最初のグリフ。
    first: u16,
    /// カバレッジの最後のグリフ。
    last: u16,
    /// indexSubTableArray の EBLC の先頭からの位置。
    array: usize,
    /// 部分表の数。
    count: usize,
}

/// 抽出したグリフのビットマップ。ビットは行ごとに連続したビット列 (行はバイトに揃えない。
/// y 行 x 列のビットは bits の (y * width + x) 番目。最上位ビットが先)。
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct BitmapGlyph {
    /// 幅 (ピクセル)。
    pub width: u8,
    /// 高さ (ピクセル)。
    pub height: u8,
    /// ペンの位置からビットマップの左端までのずれ (右向き正)。
    pub bearing_x: i8,
    /// ベースラインからビットマップの上端までのずれ (上向き正)。
    pub bearing_y: i8,
    /// ペンの進み (ピクセル)。
    pub advance: u8,
    /// 連続したビット列。
    pub bits: Vec<u8>,
}

impl BitmapGlyph {
    /// y 行 x 列のビットが立っていれば真。
    ///
    /// 篩型で絞らない: 行と列はどの値もありうる (範囲の外は偽)
    ///
    /// # 契約
    /// - 拒む: なし
    /// - 後: 範囲の外なら偽、内ならビットの値 @test(sake::gdifontsys gdifontsys::the_gdifontsys_scenario_matches_windows)
    #[flux_rs::sig(fn(&BitmapGlyph, u8, u8) -> bool)]
    pub fn bit(&self, x: u8, y: u8) -> bool {
        if x >= self.width || y >= self.height {
            return false;
        }
        let index = usize::from(y) * usize::from(self.width) + usize::from(x);
        self.bits.get(index / 8).is_some_and(|byte| byte >> (7 - index % 8) & 1 == 1)
    }

    /// 灯る画素の座標の列: (x, y) はグリフの原点から — 横は bearing_x + 列、
    /// 縦はベースラインから上向きに bearing_y − 行 − 1 (textdraw/textfont の共通の形)。
    ///
    /// 篩型で絞らない: 打ち込みは任意の読み込みの結果
    ///
    /// # 契約
    /// - 拒む: なし
    /// - 後: 灯る画素の (x, y) の列。オーバーフローなら `None` @test(sake::gdifontsys gdifontsys::the_gdifontsys_scenario_matches_windows)
    #[flux_rs::sig(fn(&BitmapGlyph) -> Option<Vec<(i64, i64)>>)]
    pub fn pixel_coords(&self) -> Option<Vec<(i64, i64)>> {
        let mut out = Vec::new();
        for y in 0..self.height {
            for x in 0..self.width {
                if self.bit(x, y) {
                    let i = i64::from(self.bearing_x).checked_add(i64::from(x))?;
                    let j = i64::from(self.bearing_y).checked_sub(i64::from(y))?.checked_sub(1)?;
                    out.push((i, j));
                }
            }
        }
        Some(out)
    }
}


/// EBLC と EBDT の表から打ち込みの一覧を作る (バイト列は複写する)。
///
/// # 契約
/// - 拒む: 読めない表、打ち込みが一つも無い、ビットの深さが 1 でなければ `None`
/// - 後: 打ち込みの一覧 @test(sake::gdifontsys gdifontsys::the_gdifontsys_scenario_matches_windows)
#[flux_rs::sig(fn(&[u8], &[u8]) -> Option<Bitmaps>)]
pub fn parse(eblc: &[u8], ebdt: &[u8]) -> Option<Bitmaps> {
    let r = Reader { bytes: eblc };
    if r.u32(0)? != 0x0002_0000 {
        return None;
    }
    let count = usize::try_from(r.u32(4)?).ok()?;
    let mut strikes = Vec::new();
    for s in 0..count {
        let at = 8usize.checked_add(s.checked_mul(48)?)?;
        let array = usize::try_from(r.u32(at)?).ok()?;
        let subs = usize::try_from(r.u32(at.checked_add(8)?)?).ok()?;
        let first = r.u16(at.checked_add(40)?)?;
        let last = r.u16(at.checked_add(42)?)?;
        let ppem = u8::try_from(eblc.get(at.checked_add(44)?).copied()?).ok()?;
        let depth = u8::try_from(eblc.get(at.checked_add(46)?).copied()?).ok()?;
        if depth != 1 {
            continue;
        }
        strikes.push(Strike { ppem, first, last, array, count: subs });
    }
    if strikes.is_empty() {
        return None;
    }
    Some(Bitmaps { eblc: eblc.to_vec(), ebdt: ebdt.to_vec(), strikes })
}

/// 索引の部分表の頭: 索引の形式・画像の形式・EBDT の画像の位置。
#[derive(Clone, Copy, Debug)]
struct Subtable {
    index_format: u16,
    image_format: u16,
    image_data: usize,
    /// 部分表の頭の EBLC の中の位置 (形式ごとの本体はこの後)。
    body: usize,
    first: u16,
}

/// 部分表を探す。
///
/// 篩型で絞らない: グリフの番号はフォントの表の任意の値
///
/// # 契約
/// - 前: `strike` は `bitmaps` の打ち込み
/// - 拒む: グリフを含む部分表が無いか読めなければ `None`
/// - 後: グリフを含む部分表
#[flux_rs::sig(fn(&Bitmaps, Strike, u16) -> Option<Subtable>)]
fn find_subtable(bitmaps: &Bitmaps, strike: Strike, glyph: u16) -> Option<Subtable> {
    let r = Reader { bytes: &bitmaps.eblc };
    for sub in 0..strike.count {
        let rec = strike.array.checked_add(sub.checked_mul(8)?)?;
        let first = r.u16(rec)?;
        let last = r.u16(rec.checked_add(2)?)?;
        let additional = usize::try_from(r.u32(rec.checked_add(4)?)?).ok()?;
        if !(first..=last).contains(&glyph) {
            continue;
        }
        let body = strike.array.checked_add(additional)?;
        let index_format = r.u16(body)?;
        let image_format = r.u16(body.checked_add(2)?)?;
        let image_data = usize::try_from(r.u32(body.checked_add(4)?)?).ok()?;
        return Some(Subtable { index_format, image_format, image_data, body, first });
    }
    None
}

/// 大小のグリフの指標: 形式 1・2 は小 (5 バイト)、形式 6・7 は大 (8 バイト)。
struct Metrics {
    height: u8,
    width: u8,
    bearing_x: i8,
    bearing_y: i8,
    advance: u8,
}

/// 指標のバイト列を読む。
///
/// # 契約
/// - 前: `bytes` は 5 バイト以上
/// - 拒む: 読めなければ `None`
/// - 後: 指標
#[flux_rs::sig(fn(&[u8]) -> Option<Metrics>)]
fn metrics(bytes: &[u8]) -> Option<Metrics> {
    Some(Metrics {
        height: *bytes.first()?,
        width: *bytes.get(1)?,
        bearing_x: i8::from_be_bytes([*bytes.get(2)?]),
        bearing_y: i8::from_be_bytes([*bytes.get(3)?]),
        advance: *bytes.get(4)?,
    })
}

/// ビットマップのビット列を連続したビット列に正規化する。
///
/// # 契約
/// - 前: `bytes` はビットマップの本体 (指標の後)。`width` と `height` はピクセル
/// - 拒む: バイト列が足りなければ `None`
/// - 後: 連続したビット列 (行はバイトに揃えない)。`aligned` なら入力の行はバイトに揃っていると読む
#[flux_rs::sig(fn(&[u8], u8, u8, bool) -> Option<Vec<u8>>)]
fn normalize_bits(bytes: &[u8], width: u8, height: u8, aligned: bool) -> Option<Vec<u8>> {
    let total = usize::from(width).checked_mul(usize::from(height))?;
    let mut out = vec![0u8; total.checked_add(7)? / 8];
    for y in 0..usize::from(height) {
        for x in 0..usize::from(width) {
            let bit = if aligned {
                let row_bytes = usize::from(width).checked_add(7)? / 8;
                let byte = *bytes.get(y.checked_mul(row_bytes)?.checked_add(x / 8)?)?;
                byte >> (7 - x % 8) & 1
            } else {
                let index = y.checked_mul(usize::from(width))?.checked_add(x)?;
                let byte = *bytes.get(index / 8)?;
                byte >> (7 - index % 8) & 1
            };
            if bit == 1 {
                let index = y * usize::from(width) + x;
                let slot = out.get_mut(index / 8)?;
                *slot |= 1u8 << (7 - index % 8);
            }
        }
    }
    Some(out)
}

/// EBDT の画像一つを読む。
///
/// # 契約
/// - 前: `ebdt` は画像のバイト列 (指標を含む)。`shared` は形式 5 のときの部分表の大きい指標
/// - 拒む: 形式が読めなければ `None`
/// - 後: グリフのビットマップ
#[flux_rs::sig(fn(&[u8], u16, Option<Metrics>) -> Option<BitmapGlyph>)]
fn decode_image(ebdt: &[u8], image_format: u16, shared: Option<Metrics>) -> Option<BitmapGlyph> {
    let (m, body, aligned) = match image_format {
        1 => (metrics(ebdt)?, 5usize, true),
        2 => (metrics(ebdt)?, 5usize, false),
        5 => (shared?, 0usize, false),
        6 => (metrics(ebdt)?, 8usize, true),
        7 => (metrics(ebdt)?, 8usize, false),
        _ => return None,
    };
    let bits = normalize_bits(ebdt.get(body..)?, m.width, m.height, aligned)?;
    Some(BitmapGlyph { width: m.width, height: m.height, bearing_x: m.bearing_x, bearing_y: m.bearing_y, advance: m.advance, bits })
}

/// 形式 2・5 の固定大きさの頭: 画像の大きさと共有の指標。
///
/// 篩型で絞らない: 部分表の位置はフォントの表の任意の値
///
/// # 契約
/// - 前: `body` は部分表の頭の位置
/// - 拒む: 読めなければ `None`
/// - 後: (画像一つのバイト数、共有の指標)
#[flux_rs::sig(fn(&Bitmaps, &Reader, usize) -> Option<(usize, Metrics)>)]
fn fixed_header(bitmaps: &Bitmaps, r: &Reader<'_>, body: usize) -> Option<(usize, Metrics)> {
    let image_size = usize::try_from(r.u32(body.checked_add(8)?)?).ok()?;
    let shared = metrics(bitmaps.eblc.get(body.checked_add(12)?..)?)?;
    Some((image_size, shared))
}

impl Bitmaps {
    /// `ppem` の打ち込みの `glyph` のビットマップを抽出する。
    ///
    /// 篩型で絞らない: ppem とグリフの番号はどの値もありうる (無ければ `None`)
    ///
    /// # 契約
    /// - 拒む: 打ち込みが無い、グリフがカバレッジに無い、索引か画像を読めなければ `None`
    /// - 後: グリフのビットマップ @test(sake::gdifontsys gdifontsys::the_gdifontsys_scenario_matches_windows)
    #[flux_rs::sig(fn(&Bitmaps, u8, u16) -> Option<BitmapGlyph>)]
    pub fn glyph(&self, ppem: u8, glyph: u16) -> Option<BitmapGlyph> {
        let strike = *self.strikes.iter().find(|s| s.ppem == ppem && glyph >= s.first && glyph <= s.last)?;
        let sub = find_subtable(self, strike, glyph)?;
        let r = Reader { bytes: &self.eblc };
        // 画像の EBDT の中の位置と、形式 5 のときの共有の指標。
        let (offset, shared) = match sub.index_format {
            1 | 3 => {
                let width = if sub.index_format == 1 { 4usize } else { 2usize };
                let index = usize::from(glyph.checked_sub(sub.first)?);
                let at = sub.body.checked_add(8usize.checked_add(index.checked_mul(width)?)?)?;
                let raw = if width == 4 { r.u32(at)? } else { u32::from(r.u16(at)?) };
                (usize::try_from(raw).ok()?, None)
            }
            2 => {
                let (image_size, shared) = fixed_header(self, &r, sub.body)?;
                let index = usize::from(glyph.checked_sub(sub.first)?);
                (image_size.checked_mul(index)?, Some(shared))
            }
            4 => {
                // 対の並び (グリフの番号・位置) を 0xFFFF まで辿る。
                let mut at = sub.body.checked_add(8)?;
                let mut found = None;
                loop {
                    let code = r.u16(at)?;
                    let off = u32::from(r.u16(at.checked_add(2)?)?);
                    if code == 0xFFFF {
                        break;
                    }
                    if code == glyph {
                        found = Some(usize::try_from(off).ok()?);
                        break;
                    }
                    // 次の対の位置が区間の終わり — 見つからなければこのグリフは無い。
                    at = at.checked_add(4)?;
                    if code > glyph {
                        break;
                    }
                }
                (found?, None)
            }
            5 => {
                let (image_size, shared) = fixed_header(self, &r, sub.body)?;
                let count = usize::try_from(r.u32(sub.body.checked_add(20)?)?).ok()?;
                let mut found = None;
                for gi in 0..count {
                    let id = r.u16(sub.body.checked_add(24usize.checked_add(gi.checked_mul(2)?)?)?)?;
                    if id == glyph {
                        found = Some(image_size.checked_mul(gi)?);
                        break;
                    }
                }
                (found?, Some(shared))
            }
            _ => return None,
        };
        let image = self.ebdt.get(sub.image_data.checked_add(offset)?..)?;
        decode_image(image, sub.image_format, shared)
    }
}
