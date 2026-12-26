//! ファイルの内容の置き場所。ブラウザやホストのファイルが持てるように、口だけを決める。

use sake_ordered::BTreeMap;

use sake_num::len64;

/// 置き場所の失敗。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StoreError {
    /// 空きが足りない。
    Full,
    /// それ以外の失敗。
    Failed,
}

/// 内容のうち、置いてある所か、隙間か。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Side {
    /// 置いてある所。
    Data,
    /// 書いたことの無い、読めば 0 の所。
    Gap,
}

/// 置き場所の大きさ。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Space {
    /// 置ける全てのバイト数。
    pub total: u64,
    /// 残りのバイト数。
    pub free: u64,
}

/// ファイルの内容を番号で持つ置き場所。番号は一度使えば二度と使わない。
pub trait Store {
    /// 空の内容を作る。
    ///
    /// # 契約
    /// - 拒む: 作れなければ `StoreError`
    /// - 後: `file` の内容は空 @test(contents_are_kept_as_written)
    /// - 変える: self
    /// - 失敗: 変えうる self — 残った内容は読まれない
    ///
    /// 篩型で絞らない: 番号はどの値でも
    #[flux_rs::spec(fn(&mut Self, u64) -> Result<(), StoreError>)]
    fn create(&mut self, file: u64) -> Result<(), StoreError>;
    /// 内容の長さ。
    ///
    /// # 契約
    /// - 拒む: 調べられなければ `StoreError`
    /// - 後: `file` の内容のバイト数 @test(contents_are_kept_as_written)
    ///
    /// 篩型で絞らない: 番号はどの値でも (無ければ失敗)
    fn size(&self, file: u64) -> Result<u64, StoreError>;
    /// `at` から読む。
    ///
    /// # 契約
    /// - 拒む: 読めなければ `StoreError`
    /// - 後: 読んだ長さ。`out` の先頭がその内容で、短いのは内容の終わりだけ @test(contents_are_kept_as_written)
    /// - 変える: self, out
    /// - 失敗: 変えうる self, out — 途中まで読むことがある
    ///
    /// 篩型で絞らない: 番号と位置はどの値でも (終わりより先なら 0)
    #[flux_rs::spec(fn(&mut Self, u64, u64, &mut [u8]) -> Result<usize, StoreError>)]
    fn read(&mut self, file: u64, at: u64, out: &mut [u8]) -> Result<usize, StoreError>;
    /// `at` へ書く。終わりより先なら、間は 0。
    ///
    /// # 契約
    /// - 拒む: 書けなければ `StoreError`
    /// - 後: `at` からの内容が `data` @test(contents_are_kept_as_written)
    /// - 変える: self
    /// - 失敗: 変えうる self — 途中まで書くことがある
    ///
    /// 篩型で絞らない: 番号と位置はどの値でも
    #[flux_rs::spec(fn(&mut Self, u64, u64, &[u8]) -> Result<(), StoreError>)]
    fn write(&mut self, file: u64, at: u64, data: &[u8]) -> Result<(), StoreError>;
    /// 長さを変える。伸びた所は 0。
    ///
    /// # 契約
    /// - 拒む: 変えられなければ `StoreError`
    /// - 後: 長さは `size` で、前からあった所の内容は変わらない @test(contents_are_kept_as_written)
    /// - 変える: self
    /// - 失敗: 変えうる self — 途中まで変わることがある
    ///
    /// 篩型で絞らない: 番号と長さはどの値でも
    #[flux_rs::spec(fn(&mut Self, u64, u64) -> Result<(), StoreError>)]
    fn resize(&mut self, file: u64, size: u64) -> Result<(), StoreError>;
    /// `at..end` の塊を、書かないまま取っておく。取っておいた塊は、読めば 0 で、[`Side::Data`] に数えない。もう取っておいた塊は、
    /// 0 の置いてある所になる (Linux の tmpfs と同じ)。`grow` なら、長さを `end` まで伸ばす。
    ///
    /// # 契約
    /// - 拒む: 空きが足りなければ `StoreError::Full`
    /// - 後: 内容は変わらず、`held` は `at..end` の塊を数える。`grow` なら長さは `end` 以上 @test(reserved_and_punched_contents_match_a_model)
    /// - 変える: self
    /// - 失敗: 何も変えない
    ///
    /// 篩型で絞らない: 番号と位置はどの値でも (`at >= end` なら塊は無い)
    #[flux_rs::spec(fn(&mut Self, u64, u64, u64, bool) -> Result<(), StoreError>)]
    fn reserve(&mut self, file: u64, at: u64, end: u64, grow: bool) -> Result<(), StoreError>;
    /// `at..end` を 0 にする。全体が入る塊は、置くのをやめる。長さは変えない。
    ///
    /// # 契約
    /// - 拒む: 調べられなければ `StoreError`
    /// - 後: `at..end` は 0 と読め、他の内容と長さは変わらない @test(reserved_and_punched_contents_match_a_model)
    /// - 変える: self
    /// - 失敗: 変えうる self — 途中まで変わることがある
    ///
    /// 篩型で絞らない: 番号と位置はどの値でも (`at >= end` なら何もしない)
    #[flux_rs::spec(fn(&mut Self, u64, u64, u64) -> Result<(), StoreError>)]
    fn punch(&mut self, file: u64, at: u64, end: u64) -> Result<(), StoreError>;
    /// 内容を置いている所の大きさ。隙間は数えない。
    ///
    /// # 契約
    /// - 拒む: 調べられなければ `StoreError`
    /// - 後: 置いている塊のバイト数 @test(gaps_take_no_room)
    ///
    /// 篩型で絞らない: 番号はどの値でも (無ければ失敗)
    fn held(&self, file: u64) -> Result<u64, StoreError>;
    /// `at` から後の、最初の `side` の位置。
    ///
    /// # 契約
    /// - 拒む: 調べられなければ `StoreError`
    /// - 後: 内容の長さより前にある、最初の `side` の位置。無ければ `None` @test(gaps_take_no_room)
    ///
    /// 篩型で絞らない: 番号と位置はどの値でも (無ければ `None`)
    fn next(&self, file: u64, at: u64, side: Side) -> Result<Option<u64>, StoreError>;
    /// 置き場所の大きさと残り。
    ///
    /// # 契約
    /// - 後: 残りは全体以下 @test(gaps_take_no_room)
    ///
    /// 篩型で絞らない: 引数を受け取らない
    fn space(&self) -> Space;
    /// 内容を捨てる。
    ///
    /// # 契約
    /// - 拒む: 捨てられなければ `StoreError`
    /// - 後: `file` の内容は無い @test(contents_are_kept_as_written)
    /// - 変える: self
    /// - 失敗: 変えうる self — 残った内容は読まれない
    ///
    /// 篩型で絞らない: 番号はどの値でも (無ければ失敗)
    #[flux_rs::spec(fn(&mut Self, u64) -> Result<(), StoreError>)]
    fn remove(&mut self, file: u64) -> Result<(), StoreError>;
}

/// 内容を置く塊の大きさ。
pub(crate) const PAGE_LEN: usize = 1 << sake_guestmem::PAGE_BITS;
pub(crate) const PAGE: u64 = 1 << sake_guestmem::PAGE_BITS;
/// 一つの塊。
#[derive(Clone, Debug, PartialEq, Eq)]
struct Page([u8; PAGE_LEN]);

/// 位置の、塊の番号と、塊の中の場所。
///
/// # 契約
/// - 後: 番号に塊の大きさを掛け、場所を足すと `at`。場所は塊の大きさより小さい @kani(a_position_is_a_page_and_a_place_in_it)
///
/// 篩型で絞らない: 位置はどの値でも
pub(crate) fn split(at: u64) -> (u64, usize) {
    let [low, high, ..] = at.to_le_bytes();
    (at / PAGE, usize::from(u16::from_le_bytes([low, high & 15])))
}

/// 一つの内容。書いた塊と、取っておいた塊 (`None`) だけを持つ。
#[derive(Clone, Debug, Default, PartialEq, Eq)]
struct Content {
    size: u64,
    pages: BTreeMap<u64, Option<Box<Page>>>,
}

/// 0 で埋めた塊。
fn blank() -> Box<Page> {
    Box::new(Page([0; PAGE_LEN]))
}

/// メモリの上の置き場所。塊を、全ての内容を合わせて `limit` バイトまで置く。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct InMemory {
    files: BTreeMap<u64, Content>,
    /// 後いくつ塊を置けるか。
    left: u64,
    /// 置ける塊の数。
    pages: u64,
}

impl InMemory {
    /// 空の置き場所。
    ///
    /// # 契約
    /// - 後: 内容は無く、合わせて `limit` バイトまで塊を置ける @test(contents_are_kept_as_written)
    ///
    /// 篩型で絞らない: 上限はどの値でも
    #[must_use]
    pub const fn new(limit: u64) -> InMemory {
        InMemory { files: BTreeMap::new(), left: limit / PAGE, pages: limit / PAGE }
    }

    /// 内容の数。
    ///
    /// # 契約
    /// - 後: 作って、まだ捨てていない内容の数 @test(contents_are_kept_as_written)
    ///
    /// 篩型で絞らない: 数を受け取らない
    #[must_use]
    pub fn count(&self) -> usize {
        self.files.len()
    }
}

impl Store for InMemory {
    /// 篩型で絞らない: 引数を受け取らない
    fn space(&self) -> Space {
        Space { total: self.pages.saturating_mul(PAGE), free: self.left.saturating_mul(PAGE) }
    }
    /// 篩型で絞らない: 番号・位置・長さはどの値でも (置けなければ断る)
    #[flux_rs::spec(fn(&mut Self, u64) -> Result<(), StoreError>)]
    fn create(&mut self, file: u64) -> Result<(), StoreError> {
        self.files.insert(file, Content::default());
        Ok(())
    }
    /// 篩型で絞らない: 番号・位置・長さはどの値でも (置けなければ断る)
    fn size(&self, file: u64) -> Result<u64, StoreError> {
        Ok(self.files.get(&file).ok_or(StoreError::Failed)?.size)
    }
    /// 篩型で絞らない: 番号・位置・長さはどの値でも (置けなければ断る)
    #[flux_rs::spec(fn(&mut Self, u64, u64, &mut [u8]) -> Result<usize, StoreError>)]
    fn read(&mut self, file: u64, at: u64, out: &mut [u8]) -> Result<usize, StoreError> {
        let content = self.files.get(&file).ok_or(StoreError::Failed)?;
        let rest = content.size.saturating_sub(at);
        let count = if len64(out.len()) <= rest { out.len() } else { usize::try_from(rest).map_err(|_| StoreError::Failed)? };
        let mut out = out.get_mut(..count).unwrap_or(&mut []);
        let (mut page, mut from) = split(at);
        while !out.is_empty() {
            let len = PAGE_LEN.saturating_sub(from).min(out.len());
            let Some((piece, rest)) = out.split_at_mut_checked(len) else { break };
            match content.pages.get(&page).and_then(Option::as_ref).and_then(|page| page.0.get(from..from.saturating_add(len))) {
                Some(kept) => piece.copy_from_slice(kept),
                None => piece.fill(0),
            }
            (out, page, from) = (rest, page.saturating_add(1), 0);
        }
        Ok(count)
    }
    /// 篩型で絞らない: 番号・位置・長さはどの値でも (置けなければ断る)
    #[flux_rs::spec(fn(&mut Self, u64, u64, &[u8]) -> Result<(), StoreError>)]
    fn write(&mut self, file: u64, at: u64, data: &[u8]) -> Result<(), StoreError> {
        let Some(last) = len64(data.len()).checked_sub(1) else { return Ok(()) };
        let last = at.checked_add(last).ok_or(StoreError::Full)?;
        let content = self.files.get_mut(&file).ok_or(StoreError::Failed)?;
        let (mut page, mut from) = split(at);
        let span = (last / PAGE).saturating_sub(page).saturating_add(1);
        let kept = len64(content.pages.range(page..=last / PAGE).count());
        self.left = self.left.checked_sub(span.saturating_sub(kept)).ok_or(StoreError::Full)?;
        let mut data = data;
        while !data.is_empty() {
            let len = PAGE_LEN.saturating_sub(from).min(data.len());
            let Some((piece, rest)) = data.split_at_checked(len) else { break };
            let place = content.pages.entry(page).or_default().get_or_insert_with(blank);
            let (_, place) = place.0.split_at_mut_checked(from).ok_or(StoreError::Failed)?;
            let (place, _) = place.split_at_mut_checked(len).ok_or(StoreError::Failed)?;
            place.copy_from_slice(piece);
            (data, page, from) = (rest, page.saturating_add(1), 0);
        }
        content.size = content.size.max(last.saturating_add(1));
        Ok(())
    }
    /// 篩型で絞らない: 番号・位置・長さはどの値でも (置けなければ断る)
    #[flux_rs::spec(fn(&mut Self, u64, u64) -> Result<(), StoreError>)]
    fn resize(&mut self, file: u64, size: u64) -> Result<(), StoreError> {
        let content = self.files.get_mut(&file).ok_or(StoreError::Failed)?;
        // (長さが同じでも、終わりより先に取っておいた塊は手放す。Linux の ftruncate と同じ)
        if size <= content.size {
            let (page, from) = split(size);
            let beyond = content.pages.split_off(&if from == 0 { page } else { page.saturating_add(1) });
            self.left = self.left.saturating_add(len64(beyond.len()));
            if from != 0
                && let Some(page) = content.pages.get_mut(&page).and_then(Option::as_mut)
            {
                let (_, rest) = page.0.split_at_mut_checked(from).ok_or(StoreError::Failed)?;
                rest.fill(0);
            }
        }
        content.size = size;
        Ok(())
    }
    /// 篩型で絞らない: 番号・位置・長さはどの値でも (置けなければ断る)
    #[flux_rs::spec(fn(&mut Self, u64, u64, u64, bool) -> Result<(), StoreError>)]
    fn reserve(&mut self, file: u64, at: u64, end: u64, grow: bool) -> Result<(), StoreError> {
        let content = self.files.get_mut(&file).ok_or(StoreError::Failed)?;
        let Some(last) = end.checked_sub(1).filter(|last| *last >= at) else { return Ok(()) };
        let (mut page, last) = (at / PAGE, last / PAGE);
        let span = last.saturating_sub(page).saturating_add(1);
        let kept = len64(content.pages.range(page..=last).count());
        self.left = self.left.checked_sub(span.saturating_sub(kept)).ok_or(StoreError::Full)?;
        while page <= last {
            let held = content.pages.contains_key(&page);
            let place = content.pages.entry(page).or_default();
            if held {
                place.get_or_insert_with(blank);
            }
            page = page.saturating_add(1);
        }
        if grow {
            content.size = content.size.max(end);
        }
        Ok(())
    }
    /// 篩型で絞らない: 番号・位置・長さはどの値でも (置けなければ断る)
    #[flux_rs::spec(fn(&mut Self, u64, u64, u64) -> Result<(), StoreError>)]
    fn punch(&mut self, file: u64, at: u64, end: u64) -> Result<(), StoreError> {
        let content = self.files.get_mut(&file).ok_or(StoreError::Failed)?;
        if at >= end {
            return Ok(());
        }
        let (first, last) = (at.div_ceil(PAGE), end / PAGE);
        if first < last {
            let mut beyond = content.pages.split_off(&first);
            let mut after = beyond.split_off(&last);
            content.pages.append(&mut after);
            self.left = self.left.saturating_add(len64(beyond.len()));
        }
        // (両端の、一部だけが入る塊は、置いたまま中を 0 にする)
        for page in [at / PAGE, end / PAGE] {
            let start = page.saturating_mul(PAGE);
            if let Some(place) = content.pages.get_mut(&page).and_then(Option::as_mut) {
                let from = usize::try_from(at.saturating_sub(start)).map_or(PAGE_LEN, |from| from.min(PAGE_LEN));
                let to = usize::try_from(end.saturating_sub(start)).map_or(PAGE_LEN, |to| to.min(PAGE_LEN));
                place.0.get_mut(from..to).unwrap_or_default().fill(0);
            }
        }
        Ok(())
    }
    /// 篩型で絞らない: 番号・位置・長さはどの値でも (置けなければ断る)
    fn held(&self, file: u64) -> Result<u64, StoreError> {
        Ok(len64(self.files.get(&file).ok_or(StoreError::Failed)?.pages.len()).saturating_mul(PAGE))
    }
    /// 篩型で絞らない: 番号・位置・長さはどの値でも (置けなければ断る)
    fn next(&self, file: u64, at: u64, side: Side) -> Result<Option<u64>, StoreError> {
        let content = self.files.get(&file).ok_or(StoreError::Failed)?;
        let mut page = at / PAGE;
        // (取っておいただけの塊は、置いてある所に数えない)
        let mut written = None;
        for (kept, place) in content.pages.range(page..) {
            match side {
                Side::Data if place.is_some() => {
                    written = Some(*kept);
                    break;
                }
                Side::Data => {}
                Side::Gap if *kept == page && place.is_some() => page = page.saturating_add(1),
                Side::Gap => break,
            }
        }
        let page = match side {
            Side::Data => written,
            Side::Gap => Some(page),
        };
        Ok(page.map(|page| page.saturating_mul(PAGE).max(at)).filter(|at| *at < content.size))
    }
    /// 篩型で絞らない: 番号・位置・長さはどの値でも (置けなければ断る)
    #[flux_rs::spec(fn(&mut Self, u64) -> Result<(), StoreError>)]
    fn remove(&mut self, file: u64) -> Result<(), StoreError> {
        let content = self.files.remove(&file).ok_or(StoreError::Failed)?;
        self.left = self.left.saturating_add(len64(content.pages.len()));
        Ok(())
    }
}
