//! 自前の libobjc: ランタイムの関数と `NSObject` のメソッドの機械語と、そのデータ (`NSObject` のクラスとセレクタの名前)。
//!
//! 一枚のコードの頁と、その次の一枚のデータの頁に置く。判断はホストの呼び出し ([`Call`]) で、機械語はメッセージを送る形だけを持つ。
//! ホストは次に呼ぶ実装を R11 に置き、引数のレジスタは変えない (`super` へ送るときの RDI と、決まったセレクタを送るときの RSI の他)。

mod calls;
mod code;
mod properties;
mod reflect;

use crate::libsystem::PAGE;
use data::data;

pub use calls::{CLASS, Call, Named, Returns, Root};
pub use loading::{Startup, startup_table};
pub use reflect::Reflect;
pub(crate) use code::Code;

/// クラスの構造体の大きさ。
const STRUCT: usize = 40;
/// データの頁の中の、`NSObject` のクラスとメタクラスと空のキャッシュの位置。
const OBJECT: usize = 0;
const META: usize = OBJECT + STRUCT;
const CACHE: usize = META + STRUCT;
/// セレクタの名前を置き始める位置。
const NAMES: usize = CACHE + 16;

/// libobjc の頁の中身。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Library {
    /// コードの頁のバイト列。
    pub code: Vec<u8>,
    /// データの頁のバイト列。
    pub data: Vec<u8>,
    /// 取り込める名前と、番地。
    pub symbols: Vec<(&'static [u8], u64)>,
    /// `NSObject` のクラスとメタクラスの番地。
    pub object: u64,
    /// 同じく、メタクラス。
    pub meta: u64,
    /// `NSObject` のインスタンスメソッドの名前と番地。
    pub methods: Vec<(&'static [u8], u64)>,
    /// `NSObject` のクラスメソッド。
    pub class_methods: Vec<(&'static [u8], u64)>,
    /// データの頁の中の、決まったセレクタの名前の番地 ([`Named::ALL`] の順)。
    pub selectors: Vec<(Named, u64)>,
    /// すぐ戻る所の番地。
    pub back: u64,
    /// RDI を返す所の番地。
    pub kept: u64,
    /// RDI を手放してから返す所の番地。
    pub released: u64,
    /// 戻り値を手渡しで受け取る関数 (`objc_retainAutoreleasedReturnValue` と `objc_unsafeClaimAutoreleasedReturnValue`) の番地。
    pub receivers: [u64; 2],
    /// `+load` を呼んでから入口へ移る呼び口 ([`startup_table`])。
    pub loader: u64,
}

impl Library {
    /// `name` の番地。
    ///
    /// # 契約
    /// - 後: この libobjc にある名前なら番地 @test(sake-mac-core objc::library::tests::every_name_has_its_place)
    #[must_use]
    pub fn find(&self, name: &[u8]) -> Option<u64> {
        named(&self.symbols, name)
    }
}

/// `symbols` の `name` の番地。
pub(crate) fn named(symbols: &[(&[u8], u64)], name: &[u8]) -> Option<u64> {
    symbols.iter().find(|(known, _)| *known == name).map(|(_, at)| *at)
}

/// `base` に置く libobjc。
///
/// # 契約
/// - 後: 取り込める名前と `NSObject` のメソッドを持つ一枚の頁に収まるコードと、データ @test(sake-mac-core objc::library::tests::every_name_has_its_place)
#[must_use]
pub fn library(base: u64) -> Library {
    let mut code = Code { bytes: Vec::new(), base };
    let (data, selectors) = data(base);
    let place = |offset: usize| base.wrapping_add(sake_num::len64(PAGE)).wrapping_add(sake_num::len64(offset));

    let send = code.send(Call::Send(Returns::Registers), Some(Returns::Registers));
    let struct_send = code.send(Call::Send(Returns::Memory), Some(Returns::Memory));
    let super_send = code.send(Call::SendSuper(Returns::Registers), None);
    let struct_super_send = code.send(Call::SendSuper(Returns::Memory), None);
    let alloc = code.send(Call::SendNamed(Named::Alloc), Some(Returns::Registers));
    let init = code.send(Call::SendNamed(Named::Init), Some(Returns::Registers));
    let new = code.send(Call::SendNamed(Named::New), Some(Returns::Registers));
    let retain = code.send(Call::SendNamed(Named::Retain), Some(Returns::Registers));
    let release = code.send(Call::SendNamed(Named::Release), Some(Returns::Registers));
    let autorelease = code.send(Call::SendNamed(Named::Autorelease), Some(Returns::Registers));
    let alloc_init = code.chain(alloc, init);
    let keep = code.keep();
    let retain_autorelease = code.chain(retain, autorelease);
    let return_autoreleased = code.send(Call::ReturnAutoreleased, Some(Returns::Registers));
    let retain_returned = code.send(Call::RetainReturned, Some(Returns::Registers));
    let claim_returned = code.send(Call::ClaimReturned, Some(Returns::Registers));
    let retain_return = code.chain(retain, return_autoreleased);
    // release して受け手を返す: push rbx ; mov rbx, rdi ; call release ; mov rax, rbx ; pop rbx ; ret
    let released = code.begin();
    code.put(&[0x53, 0x48, 0x89, 0xFB]);
    code.relative(0xE8, release);
    code.put(&[0x48, 0x89, 0xD8, 0x5B, 0xC3]);

    // objc_storeStrong(場所, 値): 値を retain して書き、前の値を release する
    let store = code.begin();
    // push rbx ; push r12 ; sub rsp, 8 ; mov rbx, rdi ; mov r12, rsi ; mov rdi, rsi ; call retain
    code.put(&[0x53, 0x41, 0x54, 0x48, 0x83, 0xEC, 0x08, 0x48, 0x89, 0xFB, 0x49, 0x89, 0xF4, 0x48, 0x89, 0xF7]);
    code.relative(0xE8, retain);
    // mov rdi, [rbx] ; mov [rbx], r12 ; add rsp, 8 ; pop r12 ; pop rbx ; jmp release
    code.put(&[0x48, 0x8B, 0x3B, 0x4C, 0x89, 0x23, 0x48, 0x83, 0xC4, 0x08, 0x41, 0x5C, 0x5B]);
    code.relative(0xE9, release);

    let pool_push = code.ask(Call::PoolPush);
    // 次のものを mov rdi, rax して release する
    let pool_pop = code.each(Call::PoolNext, |code| {
        code.put(&[0x48, 0x89, 0xC7]);
        code.relative(0xE8, release);
    }, |_| {});

    // NSObject のメソッド
    let method_alloc = code.ask(Call::Allocate);
    let method_init = code.keep();
    let method_new = code.chain(alloc, init);
    let method_class = code.ask(Call::ClassOf);
    let method_retain = code.ask(Call::Retain);
    let method_autorelease = code.ask(Call::Autorelease);
    let method_count = code.ask(Call::RetainCount);
    let back = code.begin();
    code.put(&[0xC3]);
    let method_release = code.begin();
    code.host(Call::Release);
    // jmp r11
    code.put(&[0x41, 0xFF, 0xE3]);
    // `-isEqual:` は同じ物か: xor eax, eax ; cmp rdi, rdx ; sete al ; ret
    let method_same = code.begin();
    code.put(&[0x31, 0xC0, 0x48, 0x39, 0xD7, 0x0F, 0x94, 0xC0, 0xC3]);
    // 片付け (call rax) をくり返し、mov rdi, rbx して返す
    let method_dealloc = code.each(Call::NextDestructor, |code| code.put(&[0xFF, 0xD0]), |code| {
        code.put(&[0x48, 0x89, 0xDF]);
        code.host(Call::Free);
    });

    let loader = loading::loader(&mut code);
    let taken = blocks::assembled(&mut code, retain, release);
    let mut symbols: Vec<(&'static [u8], u64)> = vec![
        (b"_objc_msgSend", send),
        (b"_objc_msgSendSuper2", super_send),
        (b"_objc_msgSend_stret", struct_send),
        (b"_objc_msgSendSuper2_stret", struct_super_send),
        (b"_objc_alloc", alloc),
        (b"_objc_alloc_init", alloc_init),
        (b"_objc_opt_new", new),
        (b"_objc_retain", retain),
        (b"_objc_release", release),
        (b"_objc_autorelease", autorelease),
        (b"_objc_retainAutorelease", retain_autorelease),
        (b"_objc_retainAutoreleasedReturnValue", retain_returned),
        (b"_objc_autoreleaseReturnValue", return_autoreleased),
        (b"_objc_retainAutoreleaseReturnValue", retain_return),
        (b"_objc_unsafeClaimAutoreleasedReturnValue", claim_returned),
        (b"_objc_storeStrong", store),
        (b"_objc_autoreleasePoolPush", pool_push),
        (b"_objc_autoreleasePoolPop", pool_pop),
        (b"__objc_empty_cache", place(CACHE)),
        (b"_OBJC_CLASS_$_NSObject", place(OBJECT)),
        (b"_OBJC_METACLASS_$_NSObject", place(META)),
    ];
    symbols.extend(taken);
    let [copy, mutable_copy] = [Named::CopyWithZone, Named::MutableCopyWithZone].map(|named| code.send(Call::SendNamed(named), Some(Returns::Registers)));
    symbols.extend(properties::functions(&mut code, properties::Sends { retain, release, autorelease, copy, mutable_copy }));
    symbols.extend(reflect::functions(&mut code));
    let methods = vec![
        (Named::Init.name(), method_init),
        (b"class".as_slice(), method_class),
        (Named::Retain.name(), method_retain),
        (Named::Release.name(), method_release),
        (Named::Autorelease.name(), method_autorelease),
        (b"retainCount".as_slice(), method_count),
        (Named::IsEqual.name(), method_same),
        (Named::Hash.name(), method_init),
        (Named::Dealloc.name(), method_dealloc),
    ];
    let class_methods = vec![(Named::Alloc.name(), method_alloc), (Named::New.name(), method_new), (b"class".as_slice(), method_class)];
    Library { code: code.bytes, data, symbols, object: place(OBJECT), meta: place(META), methods, class_methods, selectors, back, kept: keep, released, receivers: [retain_returned, claim_returned], loader }
}

#[cfg(test)]
mod tests;
mod blocks;
mod loading;
mod data;
mod numbers;
