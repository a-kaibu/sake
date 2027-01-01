//! ゲストのメモリから方法の呼び先と矩形を読む。

use sake_image::{Format, Size};
use sake_winapi::guest::{Guest, Va};
use sake_winapi::invoke::{Argument, Invoke, Returned};
use sake_winapi::args::ComObject;
use sake_winapi::invoke::Slot;
use sake_winapi::step::{Ask, Halt, Step};
use sake_winapi::word::Word;
use sake_winapi::portable::WordOut;

use crate::answering::foreign;
use crate::cases::WindowscodecsCase;
use crate::format::format_of;
use crate::listed::Listed;
use crate::source::Objects;
use crate::rect::Words;

/// 物 `this` の今の表の `slot` 番目の方法を、`args` (先頭は this) で呼ぶ頼み。表の番地の幅は `word`。表を読めなければ
/// access violation。
pub(crate) fn method(guest: &mut Guest<'_>, (this, word): (u32, Word), slot: u32, args: Vec<Argument>) -> Result<Invoke, Halt> {
    Ok(Invoke { args, ..Invoke::method(guest, (ComObject(this), word), Slot(slot), Vec::new())? })
}

/// 物のポインタ (か番地) `address` を、呼んだプログラムの番地の幅で `out` へ書く。
pub(crate) fn pointed(guest: &mut Guest<'_>, out: WordOut, address: u32) -> Result<(), Halt> {
    guest.write(out.at(), &out.width().address(address))
}

/// 呼んだプログラムの番地の幅で `at` に置かれた番地。4 GB 以上の番地は、WIC の物の番地でないので止まる。
pub(crate) fn pointer_at(guest: &mut Guest<'_>, at: WordOut) -> Result<u32, Halt> {
    match at.width() {
        Word::Narrow => Ok(u32::from_le_bytes(guest.read(at.at())?)),
        Word::Wide => u32::try_from(u64::from_le_bytes(guest.read(at.at())?)).map_err(|_| foreign()),
    }
}

/// QueryInterface の引数。IID と、インターフェイスの番地を受ける幅 `word` の場所。
pub(crate) fn queried_of(word: Word, iid: [u8; 16]) -> Vec<Argument> {
    vec![Argument::Block(iid.to_vec()), Argument::Block(word.address(0))]
}

/// 物 `this` の方法 `slot` を、this と `args` で呼ぶ頼み。
pub(crate) fn invoked(guest: &mut Guest<'_>, this: (u32, Word), slot: u32, args: Vec<Argument>) -> Result<Invoke, Halt> {
    method(guest, this, slot, core::iter::once(Argument::Value(this.0)).chain(args).collect())
}

/// [`invoked`] の呼び出しを頼んで、戻ったら `next` に続ける。
pub(crate) fn called<A: Ask + From<Invoke>, N, E: From<Halt>>(guest: &mut Guest<'_>, this: (u32, Word), slot: u32, args: Vec<Argument>, next: N) -> Result<Step<A, N>, E> {
    Ok(Step::Ask(invoked(guest, this, slot, args)?.into(), next))
}

/// GetPixelFormat (源の表の 4 番) を聞いて、戻ったら `next` に続ける。
pub(crate) fn ask_format<A: Ask + From<Invoke>, N, E: From<Halt>>(guest: &mut Guest<'_>, source: (u32, Word), next: N) -> Result<Step<A, N>, E> {
    called(guest, source, 4, vec![Argument::Block(vec![0; 16])], next)
}

/// GetSize (源の表の 3 番) を聞いて、戻ったら `next` に続ける。
pub(crate) fn ask_size<A: Ask + From<Invoke>, N, E: From<Halt>>(guest: &mut Guest<'_>, source: (u32, Word), next: N) -> Result<Step<A, N>, E> {
    called(guest, source, 3, vec![Argument::Block(vec![0; 4]), Argument::Block(vec![0; 4])], next)
}

/// WICRect の四つの語を置く引数。
pub(crate) fn rect_block(words: [u32; 4]) -> Argument {
    Argument::Block(words.iter().flat_map(|word| word.to_le_bytes()).collect())
}

/// GetPixelFormat の答えの形式。知らない形式は止まる。
pub(crate) fn format_in(returned: &Returned) -> Result<Format, Halt> {
    let guid = returned.blocks.first().and_then(|bytes| bytes.first_chunk()).ok_or_else(foreign)?;
    format_of(*guid).ok_or(Halt::Refused(WindowscodecsCase::UnmeasuredFormat.into()))
}

/// HRESULT が失敗か。
pub(crate) const fn failed(result: u32) -> bool {
    result & 0x8000_0000 != 0
}

/// 番地 `rect` の WICRect の四つの語。読めなければ access violation。
pub(crate) fn words_at(guest: &mut Guest<'_>, rect: Va) -> Result<Words, Halt> {
    let bytes = guest.read::<16>(rect)?;
    let (edges, _) = bytes.as_chunks::<4>();
    let mut words = [0; 4];
    for (word, edge) in words.iter_mut().zip(edges) {
        *word = i32::from_le_bytes(*edge);
    }
    Ok(words)
}

/// 引数の WICRect の語。NULL なら大きさ `whole` の全体。
pub(crate) fn words_of(guest: &mut Guest<'_>, rect: Va, whole: Size) -> Result<Words, Halt> {
    if rect.get() == 0 { Ok([0, 0, whole.width.cast_signed(), whole.height.cast_signed()]) } else { words_at(guest, rect) }
}

/// 源に尋ねる初期化の方法の借りる状態。
pub struct Lent<'a> {
    /// WIC の物の表。
    pub objects: &'a mut Objects,
    /// 読んだ部品の表。
    pub listed: &'a mut Listed,
    /// ゲストのメモリ。
    pub guest: Guest<'a>,
    /// 呼んだプログラムの番地の幅。ゲストの物の表を読むのに使う。
    pub word: Word,
}

impl Lent<'_> {
    /// 同じ状態を短い間だけ貸す。
    pub(crate) fn reborrow(&mut self) -> Lent<'_> {
        Lent { objects: &mut *self.objects, listed: &mut *self.listed, guest: self.guest.reborrow(), word: self.word }
    }
}

/// GetSize の答え。
pub(crate) fn size_in(returned: &Returned) -> Result<Size, Halt> {
    let word = |at: usize| returned.blocks.get(at).and_then(|bytes| bytes.first_chunk()).map(|word| u32::from_le_bytes(*word)).ok_or_else(foreign);
    Ok(Size { width: word(0)?, height: word(1)? })
}

/// 源がほかのインターフェイスに答えないこと。
pub(crate) fn alone(result: u32) -> Result<(), Halt> {
    if result & 0x8000_0000 != 0 { Ok(()) } else { Err(Halt::Refused(WindowscodecsCase::ForeignInterface.into())) }
}
