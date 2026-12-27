//! 二つの幅のスタックへ積む引数と、引数の指す写しの置き場所。

use sake_mem::guest::Va;
use sake_win16::far::{self, FarPointer, Linear, Moved, popped, pushed, pushed_even};

/// 番地 `at` へ書くバイト。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Write {
    /// 頭の番地。
    pub at: Va,
    /// 書くバイト。
    pub bytes: Vec<u8>,
}

/// 32 ビットの関数へ渡す引数。
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Arg {
    /// 値。
    Value(u32),
    /// スタックに置いた写しの番地。
    Bytes(Vec<u8>),
    /// スタックに置いた `bytes` の番地。その後ろに、別に置いた `then` の番地が続く。
    Linked {
        /// 指される写し。
        bytes: Vec<u8>,
        /// `bytes` の後ろの番地が指す写し。
        then: Vec<u8>,
    },
}

/// 32 ビットのスタックの並べ方。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Flat {
    /// 書く写し。後のものほど低い番地。
    pub writes: Vec<Write>,
    /// 戻り先の後に積む引数の語。
    pub words: Vec<u32>,
    /// 引数の指す写しの番地 (引数の順)。
    pub scratch: Vec<Va>,
    /// 写しの下の番地。戻り先と語はこの下に積む。
    pub top: u32,
}

impl Flat {
    /// 写し `bytes` を、今の先頭の下の 8 の倍数の番地に置く。
    #[flux_rs::spec(fn(&mut Self, Vec<u8>) -> Option<u32>)]
    fn put(&mut self, bytes: Vec<u8>) -> Option<u32> {
        let at = self.top.checked_sub(u32::try_from(bytes.len()).ok()?)? & !7;
        self.top = at;
        self.writes.push(Write { at: Va::new(at), bytes });
        Some(at)
    }

    /// `esp` の下に引数 `args` の写しを置く。
    ///
    /// # 契約
    /// - 拒む: スタックの番地が 0 を下回れば `None`
    /// - 後: 写しは `esp` の下に重ならずに並び、頭は 8 の倍数。写しを渡す引数の語はその番地 @test(copies_never_overlap_on_the_flat_stack)
    #[must_use]
    pub fn new(esp: u32, args: Vec<Arg>) -> Option<Flat> {
        let mut flat = Flat { writes: Vec::new(), words: Vec::new(), scratch: Vec::new(), top: esp };
        for arg in args {
            let at = match arg {
                Arg::Value(value) => {
                    flat.words.push(value);
                    continue;
                }
                Arg::Bytes(bytes) => flat.put(bytes)?,
                Arg::Linked { mut bytes, then } => {
                    let linked = flat.put(then)?;
                    bytes.extend_from_slice(&linked.to_le_bytes());
                    flat.put(bytes)?
                }
            };
            flat.scratch.push(Va::new(at));
            flat.words.push(at);
        }
        Some(flat)
    }
}

/// 16 ビットの関数を呼んだ、スタックの中身。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Called {
    /// 戻り先。
    pub ret: FarPointer,
    /// 引数 (書いた順)。
    pub args: Vec<u32>,
    /// 引数を捨てた後の SP。
    pub sp: u32,
}

impl Called {
    /// 幅が `widths` の引数と、戻り先のバイト数。
    ///
    /// # 契約
    /// - 後: [`Called::read`] の読む長さ @test(arguments_come_back_in_order)
    #[must_use]
    pub fn room(widths: &[usize]) -> usize {
        widths.iter().fold(4, |sum: usize, width| sum.saturating_add(*width))
    }

    /// SP が `sp` のときの、戻り先と引数 `frame` を読む。引数の幅は書いた順に `widths`。
    ///
    /// 引数は書いた順に積むので、最後の引数が戻り先のすぐ上にある。
    ///
    /// # 契約
    /// - 拒む: `frame` が戻り先と引数より短ければ `None`
    /// - 後: 積んだ引数を書いた順に戻す @test(arguments_come_back_in_order)
    #[must_use]
    pub fn read(sp: u32, frame: &[u8], widths: &[usize]) -> Option<Called> {
        let (ret, mut rest) = frame.split_first_chunk::<4>()?;
        let mut args = Vec::new();
        for width in widths.iter().rev() {
            let (head, left) = rest.split_at_checked(*width)?;
            let mut word = [0; 4];
            for (to, from) in word.iter_mut().zip(head) {
                *to = *from;
            }
            args.push(u32::from_le_bytes(word));
            rest = left;
        }
        args.reverse();
        let sp = popped(Moved { sp, bytes: u32::try_from(frame.len()).ok()? });
        Some(Called { ret: FarPointer::from_u32(u32::from_le_bytes(*ret)), args, sp })
    }
}

/// 16 ビットのスタックに置く写し。
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Copy16 {
    /// 中身。
    pub bytes: Vec<u8>,
    /// 中身の中の far の番地の欄。
    pub links: Vec<Link>,
}

/// 写しの中の、前に置いた写しを指す欄。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Link {
    /// 欄の位置。
    pub at: usize,
    /// 指す写しの番号 (置いた順)。
    pub to: usize,
}

/// 16 ビットの手続きの最後の引数。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Last {
    /// 値。
    Value(u32),
    /// 最後の写しの far の番地。
    Copy,
}

/// 16 ビットの手続きへ渡す引数。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Message16 {
    /// ウィンドウ。
    pub hwnd: u16,
    /// メッセージの番号。
    pub message: u16,
    /// 短い引数。
    pub word: u16,
    /// 長い引数。
    pub last: Last,
}

/// 16 ビットのスタックのセグメントと、今の先頭。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Stack16 {
    /// セレクター。
    pub selector: u16,
    /// 基底の番地。
    pub base: u32,
    /// SP。
    pub sp: u32,
}

impl Stack16 {
    /// 今の先頭の番地。
    const fn at(self) -> Va {
        Va::new(far::linear(Linear { base: self.base, offset: self.sp }))
    }
}

/// 16 ビットの手続きを呼ぶスタックの並べ方。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Entered {
    /// 書く写しと、最後に書く引数。
    pub writes: Vec<Write>,
    /// 写しの番地 (置いた順)。
    pub scratch: Vec<Va>,
    /// 手続きが始まるときの SP。
    pub sp: u32,
}

impl Entered {
    /// `stack` に `copies` を置き、手続きの引数 `message` と戻り先 `back` を積む。
    ///
    /// 引数は書いた順に積み、最後に戻り先を積む。長い値は上位が高い番地。
    ///
    /// # 契約
    /// - 拒む: 写しの欄が後の写しか中身の外を指すか、[`Last::Copy`] で写しが無ければ `None`
    /// - 後: 写しは偶数の位置に置き、欄はその far の番地。引数は far の手続きが読む並び @test(a_procedure_reads_its_arguments_and_copies)
    #[must_use]
    pub fn new(mut stack: Stack16, copies: Vec<Copy16>, message: &Message16, back: FarPointer) -> Option<Entered> {
        let (mut writes, mut scratch, mut fars) = (Vec::new(), Vec::new(), Vec::<u32>::new());
        for Copy16 { mut bytes, links } in copies {
            for Link { at, to } in links {
                bytes.get_mut(at..)?.first_chunk_mut::<4>()?.copy_from_slice(&fars.get(to)?.to_le_bytes());
            }
            stack.sp = pushed_even(Moved { sp: stack.sp, bytes: u32::try_from(bytes.len()).ok()? });
            scratch.push(stack.at());
            fars.push(FarPointer { selector: stack.selector, offset: u16::try_from(stack.sp).ok()? }.to_u32());
            writes.push(Write { at: stack.at(), bytes });
        }
        let last = match message.last {
            Last::Value(value) => value,
            Last::Copy => *fars.last()?,
        };
        let bytes = [&back.to_u32().to_le_bytes()[..], &last.to_le_bytes(), &message.word.to_le_bytes(), &message.message.to_le_bytes(), &message.hwnd.to_le_bytes()].concat();
        stack.sp = pushed(Moved { sp: stack.sp, bytes: u32::try_from(bytes.len()).ok()? });
        writes.push(Write { at: stack.at(), bytes });
        Some(Entered { writes, scratch, sp: stack.sp })
    }
}

#[cfg(test)]
mod tests;
