//! 関数を、番地の表をゲストのメモリにして呼ぶ性質。

use proptest::prelude::*;
use sake_geom::Size;
use sake_ordered::BTreeMap;

use super::*;
use crate::format::Number;
use sake_winapi::args::FromArg as _;
use sake_winapi::portable::PointerList;

const VERTEX: &[u8] = b"void main() { gl_Position = ftransform(); }\0";
const FRAGMENT: &[u8] = b"void main() { gl_FragColor = vec4(1.0); }\0";

/// 一つの文脈と、ゲストのメモリ。
struct Host {
    context: Context,
    shared: Shared,
    memory: BTreeMap<u32, u8>,
}

impl Host {
    fn new() -> Host {
        let context = Context::new(Number::new(1).unwrap().format(), Size { width: 4, height: 4 });
        let mut memory: BTreeMap<u32, u8> = (0x100..0x400).map(|at| (at, 0)).collect();
        memory.extend((0x200..).zip(VERTEX.iter().copied()));
        memory.extend((0x280..).zip(FRAGMENT.iter().copied()));
        memory.extend((0x300..).zip([0x200_u32, 0x280].into_iter().flat_map(u32::to_le_bytes)));
        Host { context, shared: Shared::default(), memory }
    }

    fn glsl(&mut self) -> Glsl<'_> {
        Glsl { current: Some((&mut self.context, &mut self.shared)), guest: Guest::sole(&mut self.memory) }
    }

    fn word(&self, at: u32) -> u32 {
        u32::from_le_bytes([0, 1, 2, 3].map(|step| self.memory.get(&at.wrapping_add(step)).copied().unwrap()))
    }

    fn value(&mut self, name: u32, pname: u32, program: bool) -> u32 {
        let arguments = (GlEnum(name), GlEnum(pname), Va::new(0x100));
        if program { get_program(self.glsl(), arguments).unwrap() } else { get_shader(self.glsl(), arguments).unwrap() };
        self.word(0x100)
    }

    fn shader(&mut self, word: u32, source: u32) -> u32 {
        let name = create_shader(self.glsl(), (GlEnum(word),)).unwrap().value;
        shader_source(self.glsl(), (GlEnum(name), GlInt(1), PointerList::from_arg(source), Va::new(0))).unwrap();
        assert_eq!(compile_shader(self.glsl(), (GlEnum(name),)).unwrap().value, 0);
        name
    }
}

proptest! {
    // 場合は二つだけで、一つずつがシェーダーの翻訳を含んで重い。
    #![proptest_config(ProptestConfig::with_cases(16))]

    /// 付けたシェーダーと使っているプログラムは、消すように言っても残り、外すかやめると消える。
    #[test]
    fn what_is_in_use_outlives_deletion(first_shaders in any::<bool>()) {
        let mut host = Host::new();
        let vertex = host.shader(0x8b31, 0x300);
        let fragment = host.shader(0x8b30, 0x304);
        let program = create_program(host.glsl(), ()).unwrap().value;
        attach_shader(host.glsl(), (GlEnum(program), GlEnum(vertex))).unwrap();
        attach_shader(host.glsl(), (GlEnum(program), GlEnum(fragment))).unwrap();
        attached_shaders(host.glsl(), (GlEnum(program), GlInt(4), Va::new(0x110), Va::new(0x120))).unwrap();
        prop_assert_eq!((host.word(0x110), host.word(0x120), host.word(0x124)), (2, vertex, fragment));
        link_program(host.glsl(), (GlEnum(program),)).unwrap();
        validate_program(host.glsl(), (GlEnum(program),)).unwrap();
        prop_assert_eq!((host.value(program, 0x8b82, true), host.value(program, 0x8b83, true)), (1, 1));
        host.context.use_program(&mut host.shared, program);
        if first_shaders {
            delete_shader(host.glsl(), (GlEnum(vertex),)).unwrap();
        }
        delete_program(host.glsl(), (GlEnum(program),)).unwrap();
        prop_assert_eq!(is_program(host.glsl(), (GlEnum(program),)).unwrap().value, 1);
        prop_assert_eq!(is_shader(host.glsl(), (GlEnum(vertex),)).unwrap().value, 1);
        host.context.use_program(&mut host.shared, 0);
        prop_assert_eq!(is_program(host.glsl(), (GlEnum(program),)).unwrap().value, 0);
        prop_assert_eq!(is_shader(host.glsl(), (GlEnum(vertex),)).unwrap().value, u32::from(!first_shaders));
        prop_assert_eq!(is_shader(host.glsl(), (GlEnum(fragment),)).unwrap().value, 1);
        prop_assert_eq!(host.context.ask_error(), None);
    }
}

proptest! {
    /// ソースは、間に入る長さの上限で切って、終わりの 0 を付けて写す。
    #[test]
    fn sources_are_copied_within_the_room(room in 0i32..64) {
        let mut host = Host::new();
        let shader = host.shader(0x8b31, 0x300);
        get_shader_source(host.glsl(), (GlEnum(shader), GlInt(room), Va::new(0x110), Va::new(0x130))).unwrap();
        let length = u32::try_from(VERTEX.len().saturating_sub(1)).unwrap();
        prop_assert_eq!(host.word(0x110), length.min(room.cast_unsigned().saturating_sub(1)));
        prop_assert_eq!(host.value(shader, 0x8b88, false), length.saturating_add(1));
        shader_log(host.glsl(), (GlEnum(shader), GlInt(room), Va::new(0x110), Va::new(0x130))).unwrap();
        prop_assert_eq!(host.word(0x110), 0);
        program_log(host.glsl(), (GlEnum(shader), GlInt(room), Va::new(0x110), Va::new(0x130))).unwrap();
        prop_assert_eq!(host.context.ask_error(), Some(GlError::InvalidOperation));
        detach_shader(host.glsl(), (GlEnum(shader), GlEnum(shader))).unwrap();
        prop_assert_eq!(host.context.ask_error(), Some(GlError::InvalidOperation));
    }

    /// 決めた場所は次のリンクから答えになる。最大以上の番号と `gl_` の名前は置けない。
    #[test]
    fn bound_places_are_answered_after_linking(index in 0_u32..40) {
        let mut host = Host::new();
        host.memory.extend((0x340..).zip(b"tint\0".iter().copied()));
        host.memory.extend((0x348..).zip(b"gl_x\0".iter().copied()));
        let program = create_program(host.glsl(), ()).unwrap().value;
        prop_assert_eq!(attribute_location(host.glsl(), (GlEnum(program), Va::new(0x340))).unwrap().value, u32::MAX);
        prop_assert_eq!(host.context.ask_error(), Some(GlError::InvalidOperation));
        bind_attribute(host.glsl(), (GlEnum(program), GlEnum(index), Va::new(0x340))).unwrap();
        prop_assert_eq!(host.context.ask_error(), (index >= 16).then_some(GlError::InvalidValue));
        bind_attribute(host.glsl(), (GlEnum(program), GlEnum(0), Va::new(0x348))).unwrap();
        prop_assert_eq!(host.context.ask_error(), Some(GlError::InvalidOperation));
        link_program(host.glsl(), (GlEnum(program),)).unwrap();
        prop_assert_eq!(attribute_location(host.glsl(), (GlEnum(program), Va::new(0x340))).unwrap().value, u32::MAX);
        prop_assert_eq!(host.context.ask_error(), None);
    }

    /// 値の問い合わせは、無いプログラムと、リンクしていないプログラムを断り、何も書かない。
    #[test]
    fn uniform_queries_refuse_without_writing(name in 0u32..6, location in -2i32..6) {
        let mut host = Host::new();
        let program = create_program(host.glsl(), ()).unwrap().value;
        let shader = host.shader(0x8b31, 0x300);
        host.memory.extend((0x110..0x114).map(|at| (at, 0x77)));
        get_uniform::<i32>(host.glsl(), (GlEnum(name), GlInt(location), Va::new(0x110))).unwrap();
        let error = if name == program || name == shader { GlError::InvalidOperation } else { GlError::InvalidValue };
        prop_assert_eq!(host.context.ask_error(), Some(error));
        prop_assert_eq!(host.word(0x110), 0x7777_7777);
    }
}

proptest! {
    /// ARB の「もの」の関数は、シェーダーとプログラムを名前の種類で分け、無い名前を拒む。
    #[test]
    fn objects_are_told_apart_by_their_names(other in 7u32..200, linked in any::<bool>()) {
        let mut host = Host::new();
        let vertex = host.shader(0x8b31, 0x300);
        let program = create_program(host.glsl(), ()).unwrap().value;
        for (name, kind) in [(vertex, 0x8b48), (program, 0x8b40)] {
            object_parameter(host.glsl(), (GlEnum(name), GlEnum(0x8b4e), Va::new(0x100))).unwrap();
            prop_assert_eq!(host.word(0x100), kind);
            info_log(host.glsl(), (GlEnum(name), GlInt(16), Va::new(0x110), Va::new(0x130))).unwrap();
            prop_assert_eq!((host.word(0x110), host.context.ask_error()), (0, None));
        }
        object_parameter(host.glsl(), (GlEnum(other), GlEnum(0x8b80), Va::new(0x100))).unwrap();
        prop_assert_eq!(host.context.ask_error(), Some(GlError::InvalidValue));
        info_log(host.glsl(), (GlEnum(other), GlInt(16), Va::new(0x110), Va::new(0x130))).unwrap();
        prop_assert_eq!(host.context.ask_error(), Some(GlError::InvalidOperation));
        if linked {
            link_program(host.glsl(), (GlEnum(program),)).unwrap();
            host.context.use_program(&mut host.shared, program);
        }
        prop_assert_eq!(get_handle(host.glsl(), (GlEnum(0x8b40),)).unwrap().value, host.context.program);
        prop_assert_eq!(get_handle(host.glsl(), (GlEnum(other),)).unwrap().value, 0);
        prop_assert_eq!(host.context.ask_error(), Some(GlError::InvalidEnum));
        delete_object(host.glsl(), (GlEnum(vertex),)).unwrap();
        delete_object(host.glsl(), (GlEnum(0),)).unwrap();
        prop_assert_eq!((is_shader(host.glsl(), (GlEnum(vertex),)).unwrap().value, host.context.ask_error()), (0, None));
        delete_object(host.glsl(), (GlEnum(other),)).unwrap();
        prop_assert_eq!(host.context.ask_error(), Some(GlError::InvalidValue));
    }
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(48))]
    /// ARB の組み立て言語のプログラムはどの名前にも無い。長さは知っている対象で 0、知らない対象は GL_INVALID_ENUM、ほかの問い合わせは断る。
    #[test]
    fn there_are_no_assembly_programs(name in any::<u32>(), target in prop_oneof![Just(0x8620_u32), Just(0x8804), any::<u32>()], pname in prop_oneof![Just(0x8627_u32), any::<u32>()]) {
        let mut host = Host::new();
        let program = create_program(host.glsl(), ()).unwrap().value;
        for asked in [name, program] {
            prop_assert_eq!(is_assembly_program(host.glsl(), (GlEnum(asked),)).unwrap().value, 0);
        }
        host.memory.extend((0x100..0x104).map(|at| (at, 0xff)));
        let answered = get_assembly_program(host.glsl(), (GlEnum(target), GlEnum(pname), Va::new(0x100)));
        let known = matches!(target, 0x8620 | 0x8804);
        prop_assert_eq!(answered.is_err(), known && pname != 0x8627);
        prop_assert_eq!(host.word(0x100), if known && pname == 0x8627 { 0 } else { u32::MAX });
        prop_assert_eq!(host.context.ask_error().is_some(), !known);
    }
}
