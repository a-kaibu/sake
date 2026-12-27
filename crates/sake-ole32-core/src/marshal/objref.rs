//! 流れに書く OBJREF の形と、代理の登録のある IID。

use sake_save::Save;

/// 流れに書く OBJREF の大きさ。
pub const OBJREF: usize = 68;
/// 流れから先に読む大きさ (印・種類・IID)。
pub const HEAD: usize = 24;
/// [`HEAD`] の、流れの読みに渡す数。
pub const HEAD_BYTES: u32 = 24;
/// 流れから後で読む大きさ。
pub const REST_BYTES: u32 = 44;
/// OBJREF の印 ("MEOW")。
const SIGNATURE: u32 = 0x574F_454D;
/// 標準の OBJREF の種類。
const STANDARD: u32 = 1;
/// 普通の旗の受け渡しが持つ公開の参照の数。
const PUBLIC_REFERENCES: u32 = 5;
/// STDOBJREF の SORF_NOPING (TABLEWEAK の受け渡しに立つ)。
const NO_PING: u32 = 1;

/// MSHLFLAGS_TABLESTRONG と MSHLFLAGS_TABLEWEAK。
const TABLE_FLAGS: u32 = 3;
/// MSHLFLAGS_TABLEWEAK。
const WEAK_FLAG: u32 = 2;

/// 進程内に代理の登録がある IID (測った中で CoMarshalInterface が通ったもの)。
pub(super) const REGISTERED: [u32; 17] = [0x1, 0xB, 0xC, 0xD, 0x20400, 0x20404, 0x100, 0x101, 0x109, 0x10B, 0x10C, 0x10E, 0x112, 0x118, 0x122, 0x0F, 0x10F];
/// 代理の登録が無いと測った IID (IDropSource)。
const UNREGISTERED: [u32; 1] = [0x121];
/// OLE の GUID (`xxxxxxxx-0000-0000-C000-000000000046`) の Data4。
const OLE_DATA4: u64 = 0xC000_0000_0000_0046;

/// IID の代理の登録。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Proxy {
    /// 登録がある。
    Registered,
    /// 登録が無い (REGDB_E_IIDNOTREG)。
    Missing,
    /// OLE の形の GUID で、登録を測っていない。
    Unmeasured,
}

/// `iid` の代理の登録。IUnknown は控えが直に扱うので渡さない。
///
/// # 契約
/// - 後: OLE の形の GUID は測った表、他の形はアプリの GUID で登録が無い @test(known_proxies)
#[must_use]
pub fn proxy(iid: [u8; 16]) -> Proxy {
    let [a, b, c, d, e, f, g, h, i, j, k, l, m, n, o, p] = iid;
    if [e, f, g, h] != [0; 4] || u64::from_be_bytes([i, j, k, l, m, n, o, p]) != OLE_DATA4 {
        return Proxy::Missing;
    }
    let number = u32::from_le_bytes([a, b, c, d]);
    if REGISTERED.contains(&number) {
        Proxy::Registered
    } else if UNREGISTERED.contains(&number) {
        Proxy::Missing
    } else {
        Proxy::Unmeasured
    }
}

/// 受け渡しを表の旗で頼んだか。
///
/// # 契約
/// - 後: TABLESTRONG か TABLEWEAK の旗があれば真 @test(objref_round_trip)
#[must_use]
pub const fn table_marshal(flags: u32) -> bool {
    flags & TABLE_FLAGS != 0
}

/// 流れに書く OBJREF の中身。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Objref {
    /// 口の IID。
    pub iid: [u8; 16],
    /// MSHLFLAGS。
    pub flags: u32,
    /// 控えの番号。
    pub stub: u64,
}

impl Objref {
    /// 流れに書くバイト。
    ///
    /// # 契約
    /// - 後: [`Objref::parse`] で控えの番号と旗の表か否かが戻る @test(objref_round_trip)
    #[must_use]
    pub fn bytes(self) -> Vec<u8> {
        let weak = if self.flags & WEAK_FLAG == 0 { 0 } else { NO_PING };
        let public = if table_marshal(self.flags) { 0 } else { PUBLIC_REFERENCES };
        let mut out = Vec::with_capacity(OBJREF);
        out.extend(SIGNATURE.to_le_bytes());
        out.extend(STANDARD.to_le_bytes());
        out.extend(self.iid);
        out.extend(weak.to_le_bytes());
        out.extend(public.to_le_bytes());
        // OXID と OID は控えの番号、IPID は番号と IID の先頭。
        out.extend(1_u64.to_le_bytes());
        out.extend(self.stub.to_le_bytes());
        out.extend(self.stub.to_le_bytes());
        out.extend(self.iid.iter().take(8));
        // 空の番地の列 (数 0 と安全の位置 0)。
        out.extend([0; 4]);
        out
    }

    /// 先頭の [`HEAD`] バイトが標準の OBJREF のものか。
    ///
    /// # 契約
    /// - 後: 印と種類が合えば真 @test(objref_round_trip)
    #[must_use]
    pub fn is_standard(head: &[u8]) -> bool {
        let word = |at: usize| head.get(at..).and_then(|rest| rest.first_chunk::<4>()).copied().map(u32::from_le_bytes);
        word(0) == Some(SIGNATURE) && word(4) == Some(STANDARD)
    }

    /// [`OBJREF`] バイトから、控えの番号と表の旗。
    ///
    /// # 契約
    /// - 拒む: 短ければ `None`
    /// - 後: [`Objref::bytes`] の値 @test(objref_round_trip)
    #[must_use]
    pub fn parse(bytes: &[u8]) -> Option<Mark> {
        let public = bytes.get(28..).and_then(|rest| rest.first_chunk::<4>()).copied().map(u32::from_le_bytes)?;
        let stub = bytes.get(40..).and_then(|rest| rest.first_chunk::<8>()).copied().map(u64::from_le_bytes)?;
        Some(Mark { stub, table: public == 0 })
    }
}

/// 流れから読んだ控えの指し方。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct Mark {
    /// 控えの番号。
    #[save(1)]
    pub stub: u64,
    /// 表の旗の受け渡しか。
    #[save(2)]
    pub table: bool,
}
