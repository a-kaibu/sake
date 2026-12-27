//! 自前の libobjc: ランタイムの関数と `NSObject` のメソッドの機械語と、そのデータ (`NSObject` のクラスとセレクタの名前)。
//!
//! 一枚のコードの頁と、その次の一枚のデータの頁に置く。判断はホストの呼び出し ([`Call`]) で、機械語はメッセージを送る形だけを持つ。
//! ホストは次に呼ぶ実装を R11 に置き、引数のレジスタは変えない (`super` へ送るときの RDI と、決まったセレクタを送るときの RSI の他)。

use sake_num::{Absent, OrAbsent as _};

use crate::appkit::library::Method;
use crate::foundation::library::Text;
use crate::libsystem::PAGE;

/// ホストの呼び出しの種類の印 (RAX の上の 8 ビット)。
pub const CLASS: u32 = 0x7E00_0000;

/// 決まったセレクタ。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Named {
    /// `alloc`
    Alloc,
    /// `init`
    Init,
    /// `new`
    New,
    /// `retain`
    Retain,
    /// `release`
    Release,
    /// `autorelease`
    Autorelease,
    /// `dealloc`
    Dealloc,
    /// `.cxx_destruct` (ARC のクラスの、インスタンス変数の片付け)
    Destruct,
}

impl Named {
    /// 全て。並びはデータの頁の名前の順。
    pub const ALL: [Self; 8] = [Self::Alloc, Self::Init, Self::New, Self::Retain, Self::Release, Self::Autorelease, Self::Dealloc, Self::Destruct];

    /// セレクタの名前。
    #[must_use]
    pub const fn name(self) -> &'static [u8] {
        match self {
            Self::Alloc => b"alloc",
            Self::Init => b"init",
            Self::New => b"new",
            Self::Retain => b"retain",
            Self::Release => b"release",
            Self::Autorelease => b"autorelease",
            Self::Dealloc => b"dealloc",
            Self::Destruct => b".cxx_destruct",
        }
    }
}

/// ホストの呼び出し。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Call {
    /// RDI の受け手へ RSI のセレクタを送る: R11 に実装を置く。
    Send,
    /// RDI の `objc_super` の受け手へ、そのクラスの上から送る: RDI を受け手にして R11 に実装を置く。
    SendSuper,
    /// RDI の受け手へ決まったセレクタを送る: RSI にセレクタ、R11 に実装を置く。
    SendNamed(Named),
    /// クラス RDI のインスタンスを確保して RAX に返す。
    Allocate,
    /// RDI のクラス (クラスならそれ自身) を RAX に返す。
    ClassOf,
    /// RDI の参照を足して RAX に返す。
    Retain,
    /// RDI の参照を減らす: R11 に、最後なら `dealloc` の実装 (RSI にセレクタ)、他はすぐ戻る所を置く。
    Release,
    /// RDI を自動解放の待ち行列に足して RAX に返す。
    Autorelease,
    /// RDI の次の `.cxx_destruct` の実装を RAX に返し、RSI にセレクタを置く。無ければ 0。
    NextDestructor,
    /// RDI のメモリを返す。
    Free,
    /// 待ち行列を始めて印を RAX に返す。
    PoolPush,
    /// 印 RDI の待ち行列の次のものを RAX に返す。無ければ 0。
    PoolNext,
    /// RDI を戻り値として自動解放する: 呼び出し元がすぐ受け取るなら、自動解放せずに手渡す。R11 に次に行く所を置く。
    ReturnAutoreleased,
    /// 戻り値 RDI を受け取って持つ: 手渡されたものはそのまま。R11 に次に行く所を置く。
    RetainReturned,
    /// 戻り値 RDI を受け取って持たない: 手渡されたものは手放す。R11 に次に行く所を置く。
    ClaimReturned,
    /// `NSString` のメソッド。レジスタはメソッドの呼び出しのまま (RDI が受け手、RDX が引数)、答えは RAX。
    Text(Text),
    /// AppKit のメソッド。
    App(Method),
}

/// libobjc の `NSObject` のクラスの番地。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Root(pub u64);

/// 番号の順。
const CALLS: [Call; 29] = [
    Call::Send,
    Call::SendSuper,
    Call::SendNamed(Named::Alloc),
    Call::SendNamed(Named::Init),
    Call::SendNamed(Named::New),
    Call::SendNamed(Named::Retain),
    Call::SendNamed(Named::Release),
    Call::SendNamed(Named::Autorelease),
    Call::Allocate,
    Call::ClassOf,
    Call::Retain,
    Call::Release,
    Call::Autorelease,
    Call::NextDestructor,
    Call::Free,
    Call::PoolPush,
    Call::PoolNext,
    Call::ReturnAutoreleased,
    Call::RetainReturned,
    Call::ClaimReturned,
    Call::Text(Text::Length),
    Call::Text(Text::CharacterAtIndex),
    Call::Text(Text::Utf8String),
    Call::Text(Text::UppercaseString),
    Call::Text(Text::LowercaseString),
    Call::Text(Text::StringByAppendingString),
    Call::Text(Text::IsEqualToString),
    Call::Text(Text::StringWithUtf8String),
    Call::Text(Text::StringWithFormat),
];

/// 全ての呼び出し (番号の順): libobjc と Foundation の後に AppKit。
fn every() -> impl Iterator<Item = Call> {
    CALLS.into_iter().chain(Method::ALL.into_iter().map(Call::App))
}

impl Call {
    /// システムコールの番号。
    ///
    /// # 契約
    /// - 後: [`Call::from_number`] で戻る番号 @test(sake-mac-core objc::library::tests::numbers_read_back)
    #[must_use]
    pub fn number(self) -> u32 {
        let found = (0_u32..).zip(every()).find(|(_, call)| *call == self);
        CLASS | found.map(|(index, _)| index).absent(Absent::NotFound, 0)
    }

    /// 番号の呼び出し。
    ///
    /// # 契約
    /// - 後: この表の番号なら呼び出し @test(sake-mac-core objc::library::tests::numbers_read_back)
    ///
    /// 篩型で絞らない: どの番号でも (無ければ None)
    #[must_use]
    pub fn from_number(number: u32) -> Option<Self> {
        (number & 0xFF00_0000 == CLASS).then(|| usize::try_from(number & 0x00FF_FFFF).ok().and_then(|index| every().nth(index)))?
    }
}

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
}

impl Library {
    /// `name` の番地。
    ///
    /// # 契約
    /// - 後: この libobjc にある名前なら番地 @test(sake-mac-core objc::library::tests::every_name_has_its_place)
    ///
    /// 篩型で絞らない: どの名前でも (無ければ None)
    #[must_use]
    pub fn find(&self, name: &[u8]) -> Option<u64> {
        named(&self.symbols, name)
    }
}

/// `symbols` の `name` の番地。
pub(crate) fn named(symbols: &[(&[u8], u64)], name: &[u8]) -> Option<u64> {
    symbols.iter().find(|(known, _)| *known == name).map(|(_, at)| *at)
}

/// 組み立てているコード。
pub(crate) struct Code {
    pub(crate) bytes: Vec<u8>,
    pub(crate) base: u64,
}

impl Code {
    /// 次の関数を 16 バイトの境に始め、番地を返す。
    pub(crate) fn begin(&mut self) -> u64 {
        self.bytes.resize(self.bytes.len().next_multiple_of(16), 0xCC);
        self.base.wrapping_add(sake_num::len64(self.bytes.len()))
    }

    pub(crate) fn put(&mut self, bytes: &[u8]) {
        self.bytes.extend_from_slice(bytes);
    }

    /// mov eax, 番号 ; syscall
    pub(crate) fn host(&mut self, call: Call) {
        self.put(&[0xB8]);
        self.put(&call.number().to_le_bytes());
        self.put(&[0x0F, 0x05]);
    }

    /// `opcode` の後に、次の命令から番地 `to` までの距離を書く。
    fn relative(&mut self, opcode: u8, to: u64) {
        self.put(&[opcode]);
        let after = self.base.wrapping_add(sake_num::len64(self.bytes.len())).wrapping_add(4);
        let [a, b, c, d, ..] = to.wrapping_sub(after).to_le_bytes();
        self.put(&[a, b, c, d]);
    }

    /// ほかの頁の `to` を呼ぶ (距離が 32 ビットに収まらないので、番地を R11 に置く): mov r11, to ; call r11
    pub(crate) fn call(&mut self, to: u64) {
        self.put(&[0x49, 0xBB]);
        self.put(&to.to_le_bytes());
        self.put(&[0x41, 0xFF, 0xD3]);
    }

    /// 引数を残して送り先を聞き、飛ぶ。`nil` なら受け手が 0 のとき 0 を返す。
    fn send(&mut self, call: Call, nil: bool) -> u64 {
        let at = self.begin();
        // push rax ; push rcx ; 呼び出し ; pop rcx ; pop rax ; jmp r11
        let mut body = Self { bytes: Vec::new(), base: 0 };
        body.put(&[0x50, 0x51]);
        body.host(call);
        body.put(&[0x59, 0x58, 0x41, 0xFF, 0xE3]);
        if nil {
            // test rdi, rdi ; jz 後ろ (送る部分は 14 バイト)
            self.put(&[0x48, 0x85, 0xFF, 0x74, 0x0E]);
        }
        self.put(&body.bytes);
        if nil {
            // xor eax, eax ; xor edx, edx ; xorps xmm0, xmm0 ; xorps xmm1, xmm1 ; ret
            self.put(&[0x31, 0xC0, 0x31, 0xD2, 0x0F, 0x57, 0xC0, 0x0F, 0x57, 0xC9, 0xC3]);
        }
        at
    }

    /// 呼び出して戻るだけの関数。
    pub(crate) fn ask(&mut self, call: Call) -> u64 {
        let at = self.begin();
        self.host(call);
        self.put(&[0xC3]);
        at
    }

    /// `first` を呼び、その戻り値を受け手にして `then` へ飛ぶ。
    fn chain(&mut self, first: u64, then: u64) -> u64 {
        let at = self.begin();
        // sub rsp, 8 ; call first ; add rsp, 8 ; mov rdi, rax ; jmp then
        self.put(&[0x48, 0x83, 0xEC, 0x08]);
        self.relative(0xE8, first);
        self.put(&[0x48, 0x83, 0xC4, 0x08, 0x48, 0x89, 0xC7]);
        self.relative(0xE9, then);
        at
    }

    /// 受け手 RDI を RBX に持ち、`next` が 0 でない答えを返す間、`body` をくり返してから `tail` を行って戻る関数。
    pub(crate) fn each(&mut self, next: Call, body: impl FnOnce(&mut Self), tail: impl FnOnce(&mut Self)) -> u64 {
        let at = self.begin();
        // push rbx ; mov rbx, rdi
        self.put(&[0x53, 0x48, 0x89, 0xFB]);
        let again = self.base.wrapping_add(sake_num::len64(self.bytes.len()));
        // mov rdi, rbx ; 次を聞く ; test rax, rax ; jz 抜ける
        self.put(&[0x48, 0x89, 0xDF]);
        self.host(next);
        self.put(&[0x48, 0x85, 0xC0, 0x74, 0]);
        let after = self.bytes.len();
        body(self);
        self.relative(0xE9, again);
        // (抜ける距離は、くり返しの本体を置くと決まる。本体は数バイト)
        let distance = self.bytes.len().saturating_sub(after).to_le_bytes();
        if let (Some(to), [low, ..]) = (self.bytes.get_mut(after.saturating_sub(1)), distance) {
            *to = low;
        }
        tail(self);
        // pop rbx ; ret
        self.put(&[0x5B, 0xC3]);
        at
    }

    /// 番地 `value` を RAX に返す関数。
    fn keep(&mut self) -> u64 {
        let at = self.begin();
        // mov rax, rdi ; ret
        self.put(&[0x48, 0x89, 0xF8, 0xC3]);
        at
    }
}

/// データの頁: `NSObject` のクラスの構造体と、セレクタの名前。
fn data(base: u64) -> (Vec<u8>, Vec<(Named, u64)>) {
    let at = |offset: usize| base.wrapping_add(sake_num::len64(PAGE)).wrapping_add(sake_num::len64(offset));
    let mut data = Vec::new();
    // クラス: isa はメタクラス、上は無し。メタクラス: isa は自分、上はクラス
    for (isa, superclass) in [(at(META), 0), (at(META), at(OBJECT))] {
        for word in [isa, superclass, at(CACHE), 0, 0] {
            data.extend_from_slice(&word.to_le_bytes());
        }
    }
    data.resize(NAMES, 0);
    let mut selectors = Vec::new();
    for named in Named::ALL {
        selectors.push((named, at(data.len())));
        data.extend_from_slice(named.name());
        data.push(0);
    }
    (data, selectors)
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

    let send = code.send(Call::Send, true);
    let super_send = code.send(Call::SendSuper, false);
    let alloc = code.send(Call::SendNamed(Named::Alloc), true);
    let init = code.send(Call::SendNamed(Named::Init), true);
    let new = code.send(Call::SendNamed(Named::New), true);
    let retain = code.send(Call::SendNamed(Named::Retain), true);
    let release = code.send(Call::SendNamed(Named::Release), true);
    let autorelease = code.send(Call::SendNamed(Named::Autorelease), true);
    let alloc_init = code.chain(alloc, init);
    let keep = code.keep();
    let retain_autorelease = code.chain(retain, autorelease);
    let return_autoreleased = code.send(Call::ReturnAutoreleased, true);
    let retain_returned = code.send(Call::RetainReturned, true);
    let claim_returned = code.send(Call::ClaimReturned, true);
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
    let back = code.begin();
    code.put(&[0xC3]);
    let method_release = code.begin();
    code.host(Call::Release);
    // jmp r11
    code.put(&[0x41, 0xFF, 0xE3]);
    // 片付け (call rax) をくり返し、mov rdi, rbx して返す
    let method_dealloc = code.each(Call::NextDestructor, |code| code.put(&[0xFF, 0xD0]), |code| {
        code.put(&[0x48, 0x89, 0xDF]);
        code.host(Call::Free);
    });

    let symbols: Vec<(&'static [u8], u64)> = vec![
        (b"_objc_msgSend", send),
        (b"_objc_msgSendSuper2", super_send),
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
    let methods = vec![
        (Named::Init.name(), method_init),
        (b"class".as_slice(), method_class),
        (Named::Retain.name(), method_retain),
        (Named::Release.name(), method_release),
        (Named::Autorelease.name(), method_autorelease),
        (Named::Dealloc.name(), method_dealloc),
    ];
    let class_methods = vec![(Named::Alloc.name(), method_alloc), (Named::New.name(), method_new), (b"class".as_slice(), method_class)];
    Library { code: code.bytes, data, symbols, object: place(OBJECT), meta: place(META), methods, class_methods, selectors, back, kept: keep, released, receivers: [retain_returned, claim_returned] }
}

#[cfg(test)]
mod tests;
