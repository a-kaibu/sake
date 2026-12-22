//! PE の二つの形: 番地が 4 バイトの PE32 (i386) と、8 バイトの PE32+ (x86-64)。
//!
//! 二つの形の違いは、番地の欄の幅と位置、機械と形の番号、再配置の種類、例外の配り方だけで、
//! 残り (セクション、export、資源、イメージの中の位置) は同じ。違いを [`Width`] に集め、読み取り
//! ([`super::parse`]) は一つだけ書く。32 ビットのローダは `Image<u32>` だけを受け取るので、x64 のイメージを渡す誤りは型で止まる。

use core::fmt::Debug;

use super::seh::{self, Handlers};
use super::unwind::{self, Functions};
use super::{PeError, u32_at};

/// 再配置で直す場所の大きさ。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Place {
    /// イメージの番地の幅の番地。
    Address,
    /// 番地の下の 32 ビット。
    Low,
}

/// 例外の配り方を読むためのヘッダの項目。
pub struct Marks {
    /// DllCharacteristics。
    pub(super) characteristics: u16,
    /// 読み込みの設定のディレクトリ (RVA と大きさ)。
    pub(super) config: Option<(u32, u32)>,
    /// 例外のディレクトリ (RVA と大きさ)。
    pub(super) exceptions: Option<(u32, u32)>,
}

/// 番地の幅: `u32` が PE32、`u64` が PE32+。
pub trait Width: Copy + Debug + Eq + 'static {
    /// COFF ヘッダの Machine。
    const MACHINE: u16;
    /// オプションヘッダの Magic。
    const MAGIC: u16;
    /// 番地のバイト数。
    const BYTES: u32;
    /// オプションヘッダの ImageBase の位置。
    const BASE: usize;

    /// `at` の番地。
    ///
    /// # 契約
    /// - 拒む: `at` から [`Width::BYTES`] バイトが外なら `None`
    /// - 後: `at` の番地 (リトルエンディアン)
    ///
    /// 篩型で絞らない: 位置はどの値でも (届かなければ None で返す全関数)
    #[flux_rs::spec(fn(&[u8], usize) -> Option<Self>)]
    fn read(bytes: &[u8], at: usize) -> Option<Self>;

    /// 64 ビットの番地。
    ///
    /// # 契約
    /// - 後: 同じ値
    ///
    /// 篩型で絞らない: 番地はどの値でも (広げるだけ)
    #[flux_rs::spec(fn(Self) -> u64)]
    fn wide(self) -> u64;

    /// `by` バイト先の番地。
    ///
    /// # 契約
    /// - 拒む: 番地の幅を越えるなら `None`
    /// - 後: `by` バイト先の番地
    ///
    /// 篩型で絞らない: 番地はどの値でも (越えれば None で返す全関数)
    #[flux_rs::spec(fn(Self, u32) -> Option<Self>)]
    fn after(self, by: u32) -> Option<Self>;

    /// 種類 `kind` の再配置の直す場所。
    ///
    /// # 契約
    /// - 拒む: この形に無い種類なら `None`
    /// - 後: 番地か、番地の下の 32 ビットか @test(sake::pe_object pe_object::every_guest_image_reads_the_same_as_object)
    ///
    /// 篩型で絞らない: 種類はどの値でも (表を引くだけ)
    #[flux_rs::spec(fn(u8) -> Option<Place>)]
    fn place(kind: u8) -> Option<Place>;

    /// 望む基底 `base` のイメージ `contents` の例外の配り方: スタックの鎖のハンドラの許しと、関数の表。
    ///
    /// # 契約
    /// - 拒む: 指された表がイメージの外なら `Malformed`
    /// - 後: PE32 は SafeSEH の許しと空の表、PE32+ は .pdata の表 (鎖が無いので、許しに印は無い) @test(sake::pe_object pe_object::every_x64_function_is_found_by_each_of_its_addresses)
    /// - 失敗: 何も変えない
    ///
    /// 篩型で絞らない: 切れ端と番地はどの値でも (届かなければ Err で返す)
    #[flux_rs::spec(fn(&[u8], Self, &Marks) -> Result<(Handlers, Functions), PeError>)]
    fn exceptions(contents: &[u8], base: Self, marks: &Marks) -> Result<(Handlers, Functions), PeError>;
}

impl Width for u32 {
    const MACHINE: u16 = 0x14C;
    const MAGIC: u16 = 0x10B;
    const BYTES: u32 = 4;
    const BASE: usize = 28;

    /// 篩型で絞らない: 位置はどの値でも (届かなければ None で返す全関数)
    #[flux_rs::spec(fn(&[u8], usize) -> Option<u32>)]
    fn read(bytes: &[u8], at: usize) -> Option<u32> {
        u32_at(bytes, at)
    }

    /// 篩型で絞らない: 番地はどの値でも (広げるだけ)
    #[flux_rs::spec(fn(u32) -> u64)]
    fn wide(self) -> u64 {
        u64::from(self)
    }

    /// 篩型で絞らない: 番地はどの値でも (越えれば None で返す全関数)
    #[flux_rs::spec(fn(u32, u32) -> Option<u32>)]
    fn after(self, by: u32) -> Option<u32> {
        self.checked_add(by)
    }

    /// 篩型で絞らない: 種類はどの値でも (表を引くだけ)
    #[flux_rs::spec(fn(u8) -> Option<Place>)]
    fn place(kind: u8) -> Option<Place> {
        (kind == HIGHLOW).then_some(Place::Address)
    }

    /// 篩型で絞らない: 切れ端と番地はどの値でも (届かなければ Err で返す)
    #[flux_rs::spec(fn(&[u8], u32, &Marks) -> Result<(Handlers, Functions), PeError>)]
    fn exceptions(contents: &[u8], base: u32, marks: &Marks) -> Result<(Handlers, Functions), PeError> {
        Ok((seh::handlers(contents, base, marks.characteristics, marks.config)?, Functions::default()))
    }
}

impl Width for u64 {
    const MACHINE: u16 = 0x8664;
    const MAGIC: u16 = 0x20B;
    const BYTES: u32 = 8;
    const BASE: usize = 24;

    /// 篩型で絞らない: 位置はどの値でも (届かなければ None で返す全関数)
    #[flux_rs::spec(fn(&[u8], usize) -> Option<u64>)]
    fn read(bytes: &[u8], at: usize) -> Option<u64> {
        let end = at.checked_add(8)?;
        Some(u64::from_le_bytes(bytes.get(at..end)?.try_into().ok()?))
    }

    /// 篩型で絞らない: 番地はどの値でも (広げるだけ)
    #[flux_rs::spec(fn(u64) -> u64)]
    fn wide(self) -> u64 {
        self
    }

    /// 篩型で絞らない: 番地はどの値でも (越えれば None で返す全関数)
    #[flux_rs::spec(fn(u64, u32) -> Option<u64>)]
    fn after(self, by: u32) -> Option<u64> {
        self.checked_add(u64::from(by))
    }

    /// 篩型で絞らない: 種類はどの値でも (表を引くだけ)
    #[flux_rs::spec(fn(u8) -> Option<Place>)]
    fn place(kind: u8) -> Option<Place> {
        match kind {
            DIR64 => Some(Place::Address),
            HIGHLOW => Some(Place::Low),
            _ => None,
        }
    }

    /// 篩型で絞らない: 切れ端と番地はどの値でも (届かなければ Err で返す)
    #[flux_rs::spec(fn(&[u8], u64, &Marks) -> Result<(Handlers, Functions), PeError>)]
    fn exceptions(contents: &[u8], _: u64, marks: &Marks) -> Result<(Handlers, Functions), PeError> {
        Ok((Handlers::Any, unwind::functions(contents, marks.exceptions)?))
    }
}

/// `IMAGE_REL_BASED_HIGHLOW`: 32 ビット全体。
const HIGHLOW: u8 = 3;
/// `IMAGE_REL_BASED_DIR64`: 64 ビット全体。
const DIR64: u8 = 10;
