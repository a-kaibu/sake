//! 関数を、番地の表をゲストのメモリにして呼ぶ性質。

use proptest::prelude::*;
use sake_winapi::alloc::{Allocate, Release};
use sake_winapi::step::{Operation, Step};

use sake_winapi::portable::PtrDiff;

use super::*;
use crate::view::testing::Host;

/// GL_ARRAY_BUFFER。
const ARRAY: GlEnum = GlEnum(0x8892);
/// GL_STATIC_DRAW。
const STATIC: GlEnum = GlEnum(0x88e4);
/// 名前と値を書く番地、元のバイトの番地、読み戻す番地、写しのブロック。
const AT: Va = Va::new(0x100);
const FROM: Va = Va::new(0x200);
const BACK: Va = Va::new(0x300);
const BLOCK: u32 = 0x400;

/// 名前を一つ作って GL_ARRAY_BUFFER に束ね、`data` を入れる。
fn filled(host: &mut Host, data: &[u8]) -> u32 {
    gen_buffers(host.view(), (GlInt(1), AT)).unwrap();
    let name = host.word(AT);
    bind_buffer(host.view(), (ARRAY, GlEnum(name))).unwrap();
    host.place(FROM, data);
    let size = PtrDiff(i64::try_from(data.len()).unwrap());
    assert!(matches!(BufferData::start(host.view(), (ARRAY, size, FROM, STATIC)), Ok(Step::Done(_))));
    name
}

proptest! {
    /// 入れた中身は読み戻せて、一部の書き換えはその所だけを変える。
    #[test]
    fn calls_fill_and_read_back(data in prop::collection::vec(any::<u8>(), 2..64), byte in any::<u8>()) {
        let mut host = Host::new();
        let name = filled(&mut host, &data);
        prop_assert_eq!(is_buffer(host.view(), (GlEnum(name),)).unwrap().value, 1);
        let size = i32::try_from(data.len()).unwrap();
        get_buffer_parameter(host.view(), (ARRAY, GlEnum(0x8764), AT)).unwrap();
        prop_assert_eq!(host.word(AT), size.cast_unsigned());
        host.place(FROM, &[byte]);
        buffer_sub_data(host.view(), (ARRAY, PtrDiff(1), PtrDiff(1), FROM)).unwrap();
        get_buffer_sub_data(host.view(), (ARRAY, PtrDiff(0), PtrDiff(i64::from(size)), BACK)).unwrap();
        let mut want = data.clone();
        want[1] = byte;
        prop_assert_eq!(host.bytes(BACK, data.len()), want);
        prop_assert_eq!(host.context.ask_error(), None);
    }

    /// 写しは中身の写しで、解くと書き換えを取り込んで返す。消すと写しを返す。
    #[test]
    fn calls_map_and_release(data in prop::collection::vec(any::<u8>(), 1..64), byte in any::<u8>()) {
        let mut host = Host::new();
        let name = filled(&mut host, &data);
        let asked = MapBuffer::start(host.view(), (ARRAY, GlEnum(0x88ba))).unwrap();
        let Step::Ask(Allocate(sizes), next) = asked else { panic!("写しを頼まない") };
        prop_assert_eq!(sizes, vec![u32::try_from(data.len()).unwrap()]);
        MapBuffer::resume(host.view(), next, Some(vec![BLOCK])).unwrap();
        prop_assert_eq!(host.bytes(Va::new(BLOCK), data.len()), data.clone());
        get_buffer_pointer(host.view(), (ARRAY, GlEnum(0x88bd), WordOut::narrow(AT))).unwrap();
        prop_assert_eq!(host.word(AT), BLOCK);
        host.place(Va::new(BLOCK), &[byte]);
        let asked = UnmapBuffer::start(host.view(), (ARRAY,)).unwrap();
        let Step::Ask(Release { block }, next) = asked else { panic!("写しを返さない") };
        prop_assert_eq!(block, BLOCK);
        prop_assert_eq!(UnmapBuffer::resume(host.view(), next, true).unwrap(), Step::Done(Answer::new(1)));
        get_buffer_sub_data(host.view(), (ARRAY, PtrDiff(0), PtrDiff(1), BACK)).unwrap();
        prop_assert_eq!(host.bytes(BACK, 1), vec![byte]);
        let Step::Ask(_, next) = MapBuffer::start(host.view(), (ARRAY, GlEnum(0x88ba))).unwrap() else { panic!("写しを頼まない") };
        MapBuffer::resume(host.view(), next, Some(vec![BLOCK])).unwrap();
        host.place(FROM, &name.to_le_bytes());
        let Step::Ask(Release { block }, left) = DeleteBuffers::start(host.view(), (GlInt(1), FROM)).unwrap() else { panic!("写しを返さない") };
        prop_assert_eq!(block, BLOCK);
        prop_assert_eq!(DeleteBuffers::resume(host.view(), left, true).unwrap(), Step::Done(Answer::new(0)));
        prop_assert_eq!(is_buffer(host.view(), (GlEnum(name),)).unwrap().value, 0);
    }
}
