//! 記述子の関数の性質。Windows との照合は guest/namedsec.c・guest/handlesec.c の縦断試験。

use proptest::prelude::*;
use sake_advapi32_core::account::{Account, USER_NAME};
use sake_advapi32_core::inherit::{Node, Parts, Record};
use sake_host::{FileToken, FoldedPath};
use sake_kernel32_core::files::chars::Chars;
use sake_kernel32_core::handles::{Handles, Object};
use sake_winapi::alloc::{Blocks, SoleHeap};
use sake_winapi::args::{Flags, Handle, Number, Psid};
use sake_winapi::error::WinError;
use sake_winapi::guest::Va;
use sake_winapi::portable::WordOut;
use sake_winapi::step::{Answer, Halt};

use super::setting::{INVALID_ACL, INVALID_OWNER, NO_TOKEN};
use super::{DACL, OWNER, PROTECTED, Securing, get_named_security_info_a, get_named_security_info_w, get_security_info, set_named_security_info_a, set_named_security_info_w, set_security_info};
use crate::files::{Access, Files, Opening, SecurityRights, Share};
use crate::looking::Seen;
use crate::testing::path;
use crate::volume::Kind;

const NONE: Va = Va::new(0);
const NAME: Va = Va::new(0x40);
const OUTS: Va = Va::new(0x80);
const ACL: Va = Va::new(0x200);
const SID: Va = Va::new(0x300);

/// `C:\d\f` だけがある機械。
struct Model {
    heap: SoleHeap,
    files: Files,
    handles: Handles,
    kind: Kind,
    elevated: bool,
    impersonating: bool,
}

impl Model {
    fn new(kind: Kind) -> Self {
        let mut heap = SoleHeap::new();
        heap.guest().write(NAME, b"f\0\0\0").unwrap();
        Self { heap, files: Files::default(), handles: Handles::default(), kind, elevated: false, impersonating: false }
    }

    fn record(&self) -> Record {
        self.files.security(&place(), if self.kind == Kind::File { Node::File } else { Node::Folder }).unwrap()
    }

    /// 受け取り先の語 (所有者・組・DACL・SACL・記述子)。
    fn outs(&mut self) -> [u32; 5] {
        self.heap.guest().words(OUTS).unwrap()
    }

    /// 権利 `rights` で開いたファイルのハンドル。
    fn open(&mut self, rights: SecurityRights) -> Handle {
        let opening = Opening { access: Access { security: rights, ..Access::READ }, share: Share::ALL, vanishes: false };
        let key = self.files.insert(FileToken(1), place(), opening, 0);
        self.handles.insert(Object::File(key)).unwrap()
    }
}

impl Securing for &mut Model {
    fn blocks(&mut self) -> &mut dyn Blocks {
        &mut self.heap
    }

    fn files(&mut self) -> &mut Files {
        &mut self.files
    }

    fn seen(&mut self, _: Va, _: Chars) -> Result<Result<Seen, WinError>, Halt> {
        Ok(Ok(Seen { path: path(&["d", "f"]), kind: self.kind, attributes: 0x20 }))
    }

    fn object(&self, handle: Handle) -> Option<Object> {
        self.handles.get(handle)
    }

    fn elevated(&self) -> bool {
        self.elevated
    }

    fn impersonating(&self) -> bool {
        self.impersonating
    }
}

fn place() -> FoldedPath {
    path(&["d", "f"]).folded()
}

/// 受け取り先の全てを渡す引数。
fn outs() -> [WordOut; 5] {
    [0, 4, 8, 12, 16].map(|offset| WordOut::narrow(OUTS.wrapping_add(offset)))
}

/// 利用者に `mask` を許す項目 `count` 個の一覧。
fn list(mask: u32, count: u16) -> Vec<u8> {
    let sid = Account::by_name(USER_NAME).unwrap().sid();
    let size = u16::try_from(sid.len()).unwrap().saturating_add(8);
    let mut bytes = [2, size.saturating_mul(count).saturating_add(8), count, 0].map(u16::to_le_bytes).concat();
    for _ in 0..count {
        bytes.extend([0, 0]);
        bytes.extend(size.to_le_bytes());
        bytes.extend(mask.to_le_bytes());
        bytes.extend(&sid);
    }
    bytes
}

fn kinds() -> impl Strategy<Value = Kind> {
    prop_oneof![Just(Kind::File), Just(Kind::Directory)]
}

proptest! {
    /// ヒープのブロックは頼んだ部分だけの記述子で、受け取り先はその中を指す。
    #[test]
    fn a_descriptor_holds_the_asked_parts(info in 0u32..8, wide: bool, kind in kinds(), named: bool) {
        let mut model = Model::new(kind);
        let expected = model.record().descriptor(Parts { owner: info & 1 != 0, group: info & 2 != 0, dacl: info & 4 != 0 }).unwrap();
        let [owner, group, dacl, sacl, descriptor] = outs();
        let done = if named {
            let args = (NAME, Number(1), Flags(info), owner, group, dacl, sacl, descriptor);
            if wide { get_named_security_info_w(&mut model, args) } else { get_named_security_info_a(&mut model, args) }
        } else {
            model.kind = Kind::File;
            let handle = model.open(SecurityRights { read_control: true, ..SecurityRights::NONE });
            get_security_info(&mut model, (handle, Number(1), Flags(info), owner, group, dacl, sacl, descriptor))
        };
        prop_assert_eq!(done, Ok(Answer::fail(WinError::INVALID_PARAMETER, 0)));
        let [owner, group, dacl, sacl, block] = model.outs();
        let expected = if named { expected } else { model.record().descriptor(Parts { owner: info & 1 != 0, group: info & 2 != 0, dacl: info & 4 != 0 }).unwrap() };
        let at = |offset: u32| if offset == 0 { 0xCCCC_CCCC } else { block.saturating_add(offset) };
        prop_assert_eq!([owner, group, dacl, sacl], [at(expected.owner), at(expected.group), at(expected.dacl), 0xCCCC_CCCC]);
        prop_assert_eq!(model.heap.read(Va::new(block), u32::try_from(expected.bytes.len()).unwrap()), expected.bytes);
    }

    /// 置いた DACL は引けば同じ項目で始まり、最後のエラーはなりすましで変わる。利用者でない所有者と正しくない一覧は何も変えない。
    #[test]
    fn what_is_set_is_read_back(mask in 1u32..0x20_0000, count in 1u16..4, protected: bool, impersonating: bool, wide: bool, kind in kinds()) {
        let mut model = Model::new(kind);
        model.impersonating = impersonating;
        let set = |model: &mut Model, info: u32, dacl: Va| {
            let args = (NAME, Number(1), Flags(info), Psid(SID.get()), Psid(0), dacl, NONE);
            if wide { set_named_security_info_w(model, args) } else { set_named_security_info_a(model, args) }
        };
        let before = model.record();
        model.heap.guest().write(SID, &Account::by_name("SYSTEM").unwrap().sid()).unwrap();
        let done = set(&mut model, OWNER, NONE);
        prop_assert_eq!(done, Ok(Answer::fail(INVALID_OWNER, INVALID_OWNER.number())));
        let done = set(&mut model, DACL, SID);
        prop_assert_eq!(done, Ok(Answer::fail(INVALID_ACL, INVALID_ACL.number())));
        prop_assert_eq!(&model.record(), &before);

        model.heap.guest().write(ACL, &list(mask, count)).unwrap();
        let info = if protected { DACL | PROTECTED } else { DACL };
        let done = set(&mut model, info, ACL);
        prop_assert_eq!(done, Ok(Answer::fail(if impersonating { WinError::INVALID_PARAMETER } else { NO_TOKEN }, 0)));
        let after = model.record();
        prop_assert_eq!((&after.owner, &after.group, after.protected), (&before.owner, &before.group, protected));
        let kept = after.dacl.unwrap();
        prop_assert_eq!(kept.len() == usize::from(count), protected);
        prop_assert!(kept.len() >= usize::from(count));
    }

    /// 記述子に触れてよいかは、ハンドルを開いたときの権利だけで決まる。
    #[test]
    fn rights_of_the_handle_decide(read_control: bool, write_dac: bool, write_owner: bool, listing: bool) {
        let mut model = Model::new(Kind::File);
        let handle = model.open(SecurityRights { read_control, write_dac, write_owner });
        let [owner, group, dacl, sacl, descriptor] = outs();
        let get = get_security_info(&mut model, (handle, Number(1), Flags(DACL), owner, group, dacl, sacl, descriptor));
        let denied = Answer::fail(WinError::ACCESS_DENIED, WinError::ACCESS_DENIED.number());
        prop_assert_eq!(get, Ok(if read_control { Answer::fail(WinError::INVALID_PARAMETER, 0) } else { denied }));
        prop_assert_eq!(get_security_info(&mut model, (Handle(0x7000), Number(1), Flags(DACL), owner, group, dacl, sacl, descriptor)), Ok(Answer::fail(WinError::INVALID_HANDLE, 6)));
        model.heap.guest().write(ACL, &list(0x1F_01FF, 1)).unwrap();
        model.heap.guest().write(SID, &Account::by_name(USER_NAME).unwrap().sid()).unwrap();
        let info = if listing { DACL } else { OWNER };
        let set = set_security_info(&mut model, (handle, Number(1), Flags(info), Psid(SID.get()), Psid(0), ACL, NONE));
        let allowed = if listing { write_dac && read_control } else { write_owner };
        let done = if listing { Answer::fail(NO_TOKEN, 0) } else { Answer::new(0) };
        prop_assert_eq!(set, Ok(if allowed { done } else { denied }));
    }
}
