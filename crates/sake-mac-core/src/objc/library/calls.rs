//! libobjc の機械語がホストに聞くこと: 決まったセレクタ、呼び出しの種類とその番号。

use sake_num::{Absent, OrAbsent as _};

use super::numbers::every;
use crate::appkit::library::Method;
use super::Reflect;
use crate::foundation::library::Added;
use crate::foundation::library::{Collection, Editing, Geometry, Info, Number, Preference, SetCall, System, Text, Value};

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
    /// `hash`
    Hash,
    /// `isEqual:`
    IsEqual,
    /// `copyWithZone:`
    CopyWithZone,
    /// `mutableCopyWithZone:`
    MutableCopyWithZone,
}

impl Named {
    /// 全て。並びはデータの頁の名前の順。
    pub const ALL: [Self; 12] = [Self::Alloc, Self::Init, Self::New, Self::Retain, Self::Release, Self::Autorelease, Self::Dealloc, Self::Destruct, Self::Hash, Self::IsEqual, Self::CopyWithZone, Self::MutableCopyWithZone];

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
            Self::Hash => b"hash",
            Self::IsEqual => b"isEqual:",
            Self::CopyWithZone => b"copyWithZone:",
            Self::MutableCopyWithZone => b"mutableCopyWithZone:",
        }
    }
}

/// メソッドが値を返す場所。構造体を呼び出し元のメモリに返す送り (`_stret`) は、RDI がその番地で、受け手とセレクタが一つ後ろに来る。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Returns {
    /// レジスタ。受け手は RDI、セレクタは RSI。
    Registers,
    /// 呼び出し元のメモリ。番地は RDI、受け手は RSI、セレクタは RDX。
    Memory,
}

/// ホストの呼び出し。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Call {
    /// 受け手へセレクタを送る ([`Returns`] のレジスタ): R11 に実装を置く。
    Send(Returns),
    /// `objc_super` の受け手へ、そのクラスの上から送る: 受け手のレジスタを `objc_super` の受け手にして、R11 に実装を置く。
    SendSuper(Returns),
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
    /// オブジェクトでない物を取り込むブロックは測っていない。
    BlockField,
    /// `-[NSObject retainCount]`
    RetainCount,
    /// `NSLog` と Foundation の情報のメソッド。レジスタはメソッドの呼び出しのままで、RCX は R10 に移す。
    Info(Info),
    /// `NSDictionary` と `NSAttributedString` のメソッド。レジスタはメソッドの呼び出しのままで、RCX は R10 に移す。
    Value(Value),
    /// 配列と辞書。
    Collection(Collection),
    /// `NSNumber` のメソッド。
    Number(Number),
    /// 集合。
    Set(SetCall),
    /// `NSUserDefaults` のメソッド。
    Preference(Preference),
    /// 文字列を作る・切り出す・書き換えるメソッド。
    Editing(Editing),
    /// Foundation の矩形の関数。
    Geometry(Geometry),
    /// 時計、辞書、ゾーンの関数を行う。
    System(System),
    /// `NSIndexSet` とロックのメソッド。レジスタはメソッドの呼び出しのままで、RCX は R10 に移す。
    Added(Added),
    /// ランタイムの関数。
    Reflect(Reflect),
    /// AppKit のメソッド。
    App(Method),
}

/// libobjc の `NSObject` のクラスの番地。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Root(pub u64);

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
    #[must_use]
    pub fn from_number(number: u32) -> Option<Self> {
        (number & 0xFF00_0000 == CLASS).then(|| usize::try_from(number & 0x00FF_FFFF).ok().and_then(|index| every().nth(index)))?
    }
}
