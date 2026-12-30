//! 証明書の入れ物の中の証明書を渡し、放す関数。計算は [`crate::cert`]。

use sake_save::Save;
use sake_winapi::alloc::{Heap, Heaped};
use sake_winapi::args::Flags;
use sake_winapi::error::WinError;
use sake_winapi::guest::{Guest, Va};
use sake_winapi::step::{Answer, Halt, Operation, Step};
use sake_winapi::word::Word;

use super::{Crypt32Case, Handed, Store, View, refused, word_at};
use crate::cert::{self, Place, Wanted};
use crate::signed::{self, SignedData};

#[cfg(test)]
mod tests;

/// CERT_FIND_SUBJECT_CERT。
const FIND_SUBJECT: u32 = 0x000b_0000;
/// X509_ASN_ENCODING の下位の 16 ビット。
pub(super) const X509_ENCODING: u32 = 1;
/// 名前の長さと属性の OID の上限。
pub(super) const NAME_LIMIT: usize = 0x1_0000;

/// CRYPT_DATA_BLOB (`at` の大きさと番地) の指すバイト。
pub(super) fn read_blob(guest: &mut Guest<'_>, word: Word, at: Va) -> Result<Vec<u8>, Halt> {
    let unread = || refused(Crypt32Case::UnreadablePointer);
    let size = word_at(guest, at)?;
    let (pointer_at, high_at) = cert::blob_pointer(word, at.get());
    let data = word_at(guest, Va::new(pointer_at))?;
    // x64 の番地の上半分が 0 でなければ 4 GiB から先で読めない。
    if let Some(high_at) = high_at
        && word_at(guest, Va::new(high_at))? != 0
    {
        return Err(unread());
    }
    let size = usize::try_from(size).ok().filter(|&size| size <= NAME_LIMIT).ok_or_else(unread)?;
    sake_winapi::step::refuse_fault(guest.read_vec(Va::new(data), size), Crypt32Case::UnreadablePointer)
}

/// `handed` の指す証明書の、`read` が取り出すもの。
pub(super) fn read_handed<T>(handed: &Handed, read: impl FnOnce(&signed::Certificate<'_>) -> T) -> Result<T, Halt> {
    let broken = |what| Halt::Broken(sake_core::end::Broken::State(what));
    let data = signed::signed_data(&handed.message).ok_or_else(|| broken("渡した署名が読めない"))?;
    let certificate = cert::enumerated(&data, sake_num::host_len(handed.at)).ok_or_else(|| broken("無い証明書の番号"))?;
    Ok(read(certificate))
}

/// 探し方。
enum Pick {
    /// 次の証明書。
    Next,
    /// 発行者と通し番号の合う次の証明書。
    Subject {
        /// 発行者の名前の DER。
        issuer: Vec<u8>,
        /// 通し番号。
        serial: Vec<u8>,
    },
}

impl Pick {
    fn pick(&self, data: &SignedData<'_>, from: usize) -> Option<usize> {
        match self {
            Pick::Next => (from < data.certificates.len()).then_some(from),
            Pick::Subject { issuer, serial } => cert::find(data, Wanted { issuer, serial }, from),
        }
    }
}

/// ヒープの返事を待つ所。
#[derive(Clone, Debug, PartialEq, Eq, Save)]
pub enum Waiting {
    /// 前の CERT_CONTEXT を放している。
    Releasing(Chosen),
    /// 次の CERT_CONTEXT の場所を取っている。
    Taking(Box<Handed>),
    /// CertFreeCertificateContext が放している。
    Freeing,
}

/// 前のものを放した後で渡す証明書。
#[derive(Clone, Debug, PartialEq, Eq, Save)]
pub enum Chosen {
    /// 無い。
    Nothing,
    /// この証明書。
    Certificate(Box<Handed>),
}

/// ヒープを頼む一歩。
type Flow = Step<Heap, Waiting>;

/// 番地 `base` に置く `handed` の CERT_CONTEXT。
fn built(handed: &Handed, word: Word, base: u32) -> Result<Vec<u8>, Halt> {
    let store = handed.store;
    read_handed(handed, |certificate| cert::context(certificate, Place { word, base, store }))?.ok_or_else(|| refused(Crypt32Case::UnreadCertificate))
}

/// 選んだ証明書の場所を頼む。無ければ NULL と CRYPT_E_NOT_FOUND。
fn take(word: Word, chosen: Chosen) -> Result<Flow, Halt> {
    let handed = match chosen {
        Chosen::Nothing => return Ok(Step::Done(Answer::wide(Some(WinError::CRYPT_NOT_FOUND), 0))),
        Chosen::Certificate(handed) => handed,
    };
    // 大きさは置く番地によらないので、番地 0 で作って確保してから作り直す。
    let size = sake_num::len32(built(&handed, word, 0)?.len()).ok_or_else(|| refused(Crypt32Case::UnreadCertificate))?;
    Ok(Step::Ask(Heap::Take(size), Waiting::Taking(handed)))
}

/// 渡している CERT_CONTEXT `context` を状態から外し、ヒープへ返すよう頼む。
fn release(state: &mut Store, context: u32, next: Waiting) -> Result<Flow, Halt> {
    state.contexts.remove(&context).ok_or_else(|| refused(Crypt32Case::UnknownHandle))?;
    Ok(Step::Ask(Heap::Free(context), next))
}

/// `previous` の次から `pick` の選ぶ証明書を渡し、`previous` は放す。
fn next_certificate(view: View<'_>, (store, previous): (u32, u32), pick: &Pick) -> Result<Flow, Halt> {
    let message = view.state.stores.get(&store).ok_or_else(|| refused(Crypt32Case::UnknownHandle))?.clone();
    let from = if previous == 0 {
        0
    } else {
        let handed = view.state.contexts.get(&previous).ok_or_else(|| refused(Crypt32Case::UnknownHandle))?;
        sake_num::host_len(handed.at).saturating_add(1)
    };
    let data = signed::signed_data(&message).ok_or_else(|| refused(Crypt32Case::UnreadCertificate))?;
    let at = pick.pick(&data, from).map(|at| sake_num::len32(at).ok_or_else(|| refused(Crypt32Case::UnreadCertificate))).transpose()?;
    let chosen = match at {
        Some(at) => Chosen::Certificate(Box::new(Handed { message, at, store })),
        None => Chosen::Nothing,
    };
    if previous == 0 { take(view.word, chosen) } else { release(view.state, previous, Waiting::Releasing(chosen)) }
}

/// ヒープの返事で先へ進む。
fn resumed(mut view: View<'_>, next: Waiting, reply: Heaped) -> Result<Flow, Halt> {
    let broken = |what| Halt::Broken(sake_core::end::Broken::State(what));
    match next {
        Waiting::Releasing(chosen) => {
            freed(reply)?;
            take(view.word, chosen)
        }
        Waiting::Taking(handed) => {
            let Heaped::Block(Some(base)) = reply else { return Err(refused(Crypt32Case::HeapExhausted)) };
            let bytes = built(&handed, view.word, base)?;
            view.guest.write(Va::new(base), &bytes).map_err(|_| broken("確保したばかりの場所に書けない"))?;
            view.state.contexts.insert(base, *handed);
            Ok(Step::Done(Answer::wide(None, u64::from(base))))
        }
        Waiting::Freeing => {
            freed(reply)?;
            Ok(Step::Done(Answer::new(1)))
        }
    }
}

fn freed(reply: Heaped) -> Result<(), Halt> {
    if reply != Heaped::Freed(true) {
        return Err(Halt::Broken(sake_core::end::Broken::State("CERT_CONTEXT を解放できない")));
    }
    Ok(())
}

/// `CertFindCertificateInStore(入れ物, 符号化, 旗, 探し方, 探すもの, 前の証明書)`。
///
/// # 契約
/// - 拒む: CERT_FIND_SUBJECT_CERT でない探し方、渡していないハンドル、読めない番地、並べ方を測っていない証明書、尽きたヒープは `Refused`
/// - 後: 合う次の証明書の CERT_CONTEXT、無ければ NULL と CRYPT_E_NOT_FOUND。前の証明書は放す @test(sake::guests sigcert::the_default_host_matches_windows)
pub struct FindCertificate;

impl Operation for FindCertificate {
    type Args = (Va, Flags, Flags, Flags, Va, Va);
    type State<'a> = View<'a>;
    type Ask = Heap;
    type Next = Waiting;

    fn start(mut view: View<'_>, (store, Flags(encoding), Flags(flags), Flags(kind), wanted, previous): Self::Args) -> Result<Flow, Halt> {
        if kind != FIND_SUBJECT || flags != 0 || encoding & 0xffff != X509_ENCODING {
            return Err(refused(Crypt32Case::UnreadSearch));
        }
        let [serial_at, issuer_at] = cert::serial_and_issuer(view.word, wanted.get());
        let serial = read_blob(&mut view.guest, view.word, Va::new(serial_at))?;
        let issuer = read_blob(&mut view.guest, view.word, Va::new(issuer_at))?;
        next_certificate(view, (store.get(), previous.get()), &Pick::Subject { issuer, serial })
    }

    fn resume(view: View<'_>, next: Waiting, reply: Heaped) -> Result<Flow, Halt> {
        resumed(view, next, reply)
    }
}

/// `CertEnumCertificatesInStore(入れ物, 前の証明書)`。
///
/// # 契約
/// - 拒む: 渡していないハンドル、並べ方を測っていない証明書、尽きたヒープは `Refused`
/// - 後: 次の証明書の CERT_CONTEXT、尽きれば NULL と CRYPT_E_NOT_FOUND。前の証明書は放す @test(sake::guests sigcert::the_default_host_matches_windows)
pub struct EnumCertificates;

impl Operation for EnumCertificates {
    type Args = (Va, Va);
    type State<'a> = View<'a>;
    type Ask = Heap;
    type Next = Waiting;

    fn start(view: View<'_>, (store, previous): Self::Args) -> Result<Flow, Halt> {
        next_certificate(view, (store.get(), previous.get()), &Pick::Next)
    }

    fn resume(view: View<'_>, next: Waiting, reply: Heaped) -> Result<Flow, Halt> {
        resumed(view, next, reply)
    }
}

/// `CertFreeCertificateContext(証明書)`。NULL は何もしない。
///
/// # 契約
/// - 拒む: 渡していない番地は `Refused`
/// - 後: ヒープへ返して TRUE @test(sake::guests sigcert::the_default_host_matches_windows)
pub struct FreeContext;

impl Operation for FreeContext {
    type Args = (Va,);
    type State<'a> = View<'a>;
    type Ask = Heap;
    type Next = Waiting;

    fn start(view: View<'_>, (context,): Self::Args) -> Result<Flow, Halt> {
        if context.get() == 0 {
            return Ok(Step::Done(Answer::new(1)));
        }
        release(view.state, context.get(), Waiting::Freeing)
    }

    fn resume(view: View<'_>, next: Waiting, reply: Heaped) -> Result<Flow, Halt> {
        resumed(view, next, reply)
    }
}
