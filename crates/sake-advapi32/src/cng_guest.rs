//! bcrypt と ncrypt が、ゲストの鍵の引数を読み、答えを書くもの。

use sake_advapi32_core::random::Stream;
use sake::end::End;
use sake::guest::{Va, host_len};
use sake::win::word::Word;
use sake::win::portable::PaddingAt;
use sake::win::Reply;
use sake::win::abi::{self, Guest};
use sake::win::api::unsupported;
use sake::win::cases::Case;
use sake::win::args::Capacity;
use sake::win::ctx::{Ctx, DllState};
use sake_cng_core::{Hash, InfoForm, Output, Padding, Pointers};

/// 読むバイト列の上限 (これより長いものは測っていない)。
const BYTES_LIMIT: usize = 1 << 16;
/// 読む名前の単位の上限 (これより長い名前は測っていない)。
const NAME_LIMIT: usize = 256;
/// 鍵の名前として読む長さの上限。
const KEY_NAME_LIMIT: usize = 4096;

/// 扱わない使い方の止まり方: 呼んだ API と、その理由。
#[derive(Clone, Copy)]
pub(crate) struct Refusal {
    /// API の名前。
    pub(crate) api: &'static str,
    /// 理由。
    pub(crate) case: Case,
}

impl Refusal {
    /// 扱わない使い方での終わり。
    pub(crate) fn end(self) -> End {
        unsupported(self.api, self.case)
    }
}

/// `at` から `len` バイトを読む。
///
/// # 契約
/// - 拒む: 読めないか長すぎれば `Unsupported`
/// - 後: 読んだバイト列。長さ 0 なら番地を読まない @test(sake::guests bcryptkey::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 読むために借りるだけで何も変えない
pub(crate) fn bytes_at<D: DllState>(ctx: &mut Ctx<'_, '_, D>, refusal: Refusal, at: Va, len: Capacity) -> Result<Vec<u8>, End> {
    let len = host_len(len.0);
    if len == 0 {
        return Ok(Vec::new());
    }
    if len > BYTES_LIMIT {
        return Err(refusal.end());
    }
    match abi::read_vec(ctx.process(), ctx.env(), at, len).or_fault()? {
        Ok(bytes) => Ok(bytes),
        Err(_) => Err(refusal.end()),
    }
}

/// `at` の語を読む。
pub(crate) fn word_at<D: DllState>(ctx: &mut Ctx<'_, '_, D>, refusal: Refusal, at: Va) -> Result<u32, End> {
    let bytes = bytes_at(ctx, refusal, at, Capacity(4))?;
    let Some(word) = bytes.first_chunk::<4>() else { return Err(refusal.end()) };
    Ok(u32::from_le_bytes(*word))
}

/// `at` の番地の欄 (幅 `width`) を読む。
///
/// # 契約
/// - 拒む: 読めないか、4 GiB から先の番地は `Unsupported`
/// - 後: 番地 @test(sake::guests x64ncrypt::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 読むために借りるだけで何も変えない
pub(crate) fn pointer_at<D: DllState>(ctx: &mut Ctx<'_, '_, D>, refusal: Refusal, at: Va, width: Word) -> Result<Va, End> {
    match width {
        Word::Narrow => Ok(Va::new(word_at(ctx, refusal, at)?)),
        Word::Wide => {
            let bytes = bytes_at(ctx, refusal, at, Capacity(8))?;
            let Some(pointer) = bytes.first_chunk::<8>() else { return Err(refusal.end()) };
            u32::try_from(u64::from_le_bytes(*pointer)).map(Va::new).map_err(|_| refusal.end())
        }
    }
}

/// 呼んだ幅の番地の欄。
pub(crate) const fn pointers(width: Word) -> Pointers {
    match width {
        Word::Narrow => Pointers::Four,
        Word::Wide => Pointers::Eight,
    }
}

/// `at` へ書く。書けなければ `Unsupported`。
pub(crate) fn write<D: DllState>(ctx: &mut Ctx<'_, '_, D>, refusal: Refusal, at: Va, bytes: &[u8]) -> Result<(), End> {
    match abi::write_bytes(ctx.process(), ctx.env(), at, bytes).or_fault()? {
        Ok(()) => Ok(()),
        Err(_) => Err(refusal.end()),
    }
}

/// NULL なら `None`、他は名前の単位を読む。
///
/// # 契約
/// - 拒む: 読めないか 256 単位より長い名前は `Unsupported`
/// - 後: 終わりの 0 を除く単位 @test(sake::guests bcryptrng::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 読むために借りるだけで何も変えない
pub(crate) fn name_at<D: DllState>(ctx: &mut Ctx<'_, '_, D>, refusal: Refusal, at: Va) -> Result<Option<Vec<u16>>, End> {
    text_at(ctx, refusal, at, NAME_LIMIT)
}

/// NULL なら `None`、他は鍵の名前の単位を読む。Windows が受けるより長い名前も、長すぎると答えるために読む。
///
/// # 契約
/// - 拒む: 読めないか、[`KEY_NAME_LIMIT`] 以上の名前は `Unsupported`
/// - 後: NULL は `None` @test(sake::guests ncryptname::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 読むために借りるだけで何も変えない
pub(crate) fn key_name_at<D: DllState>(ctx: &mut Ctx<'_, '_, D>, refusal: Refusal, at: Va) -> Result<Option<Vec<u16>>, End> {
    text_at(ctx, refusal, at, KEY_NAME_LIMIT)
}

fn text_at<D: DllState>(ctx: &mut Ctx<'_, '_, D>, refusal: Refusal, at: Va, limit: usize) -> Result<Option<Vec<u16>>, End> {
    if at.get() == 0 {
        return Ok(None);
    }
    match abi::read_wide(ctx.process(), ctx.env(), at, limit).or_fault()? {
        Ok(Some(text)) => Ok(Some(text.units().to_vec())),
        Ok(None) | Err(_) => Err(refusal.end()),
    }
}

/// padding info `at` を、形 `form` で読む。
///
/// # 契約
/// - 拒む: 読めないもの、測っていないハッシュの名前、名前が NULL の PSS は `Unsupported`
/// - 後: NULL なら無し。PKCS1 か PSS の形で読み、形を言わない旗では読まない @test(sake::guests bcryptkey::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 読むために借りるだけで何も変えない
fn padding_at<D: DllState>(ctx: &mut Ctx<'_, '_, D>, refusal: Refusal, info: PaddingAt, form: InfoForm) -> Result<Padding, End> {
    let at = info.at();
    if at.get() == 0 {
        return Ok(Padding::None);
    }
    if form == InfoForm::Unread {
        return Ok(Padding::Unread);
    }
    let name = pointer_at(ctx, refusal, at, info.width())?;
    let hash = match name_at(ctx, refusal, name)? {
        Some(name) => Some(Hash::named(&name).ok_or(refusal.end())?),
        None => None,
    };
    if form == InfoForm::Pkcs1 {
        return Ok(Padding::Pkcs1(hash));
    }
    let hash = hash.ok_or(refusal.end())?;
    let salt = host_len(word_at(ctx, refusal, Va::new(pointers(info.width()).after_one(at.get())))?);
    Ok(Padding::Pss { hash, salt })
}

/// 署名と確かめの引数: 形 `form` で読んだ padding info と、ハッシュ。
pub(crate) fn signed_input<D: DllState>(ctx: &mut Ctx<'_, '_, D>, refusal: Refusal, form: InfoForm, (padding, hash, length): (PaddingAt, Va, Capacity)) -> Result<(Padding, Vec<u8>), End> {
    let padding = padding_at(ctx, refusal, padding, form)?;
    Ok((padding, bytes_at(ctx, refusal, hash, length)?))
}

/// `output` を `result` と `out` へ書いて状態を返す。
pub(crate) fn give<D: DllState>(ctx: &mut Ctx<'_, '_, D>, refusal: Refusal, output: Output, (out, result): (Va, Va)) -> Result<Reply, End> {
    if let Some(length) = output.length {
        let Ok(length) = u32::try_from(length) else { return Err(refusal.end()) };
        write(ctx, refusal, result, &length.to_le_bytes())?;
    }
    if let Some(bytes) = output.bytes {
        write(ctx, refusal, out, &bytes)?;
    }
    Ok(Reply::Return(output.status))
}

/// 出力先 `out` の大きさ。NULL なら `None`。
pub(crate) fn room(out: Va, length: Capacity) -> Option<usize> {
    if out.get() == 0 { None } else { Some(host_len(length.0)) }
}

/// 並び `stream` の次の種を取り、使った数 `used` を進める。
pub(crate) fn seed(stream: Stream, used: &mut u64) -> [u8; 32] {
    let seed = stream.seed(*used);
    *used = seed.used;
    seed.bytes
}
