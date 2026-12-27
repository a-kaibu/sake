//! CreateSurface の検査と面の性質の語の性質。実機の答えとの一致は guest/ddcreate・ddmips・ddmany が見る。

use proptest::prelude::*;

use super::*;

/// 旗の一覧から、どれかを混ぜた語。
fn mixed(bits: &'static [u32]) -> impl Strategy<Value = u32> {
    proptest::collection::vec(proptest::sample::select(bits), 0..5).prop_map(|picked| picked.iter().fold(0, |word, bit| word | bit))
}

const CAPS: &[u32] = &[
    DDSCAPS_ALPHA, DDSCAPS_BACKBUFFER, DDSCAPS_COMPLEX, DDSCAPS_FLIP, DDSCAPS_FRONTBUFFER, DDSCAPS_OFFSCREENPLAIN, DDSCAPS_OVERLAY, DDSCAPS_PRIMARYSURFACE, DDSCAPS_SYSTEMMEMORY, DDSCAPS_TEXTURE,
    DDSCAPS_VIDEOMEMORY, DDSCAPS_WRITEONLY, DDSCAPS_ZBUFFER, DDSCAPS_OWNDC, DDSCAPS_MIPMAP, DDSCAPS_EXECUTEBUFFER, DDSCAPS_LOCALVIDMEM, DDSCAPS_NONLOCALVIDMEM,
];

const CAPS2: &[u32] = &[DDSCAPS2_CUBEMAP, 0x400, 0x800, DDSCAPS2_MIPMAPSUBLEVEL, DDSCAPS2_MANAGED, DDSCAPS2_VOLUME, DDSCAPS2_NOTUSERLOCKABLE];

const FLAGS: &[u32] = &[DDSD_HEIGHT, DDSD_WIDTH, DDSD_BACKBUFFERCOUNT, DDSD_MIPMAPCOUNT, DDSD_PIXELFORMAT, DDSD_ZBUFFERBITDEPTH, DDSD_ALPHABITDEPTH, DDSD_LPSURFACE];

prop_compose! {
    fn requests()(
        (first, long, seventh) in any::<(bool, bool, bool)>(),
        caps in mixed(CAPS),
        caps2 in mixed(CAPS2),
        flags in mixed(FLAGS),
        (width, height) in (0..70u32, 0..70u32),
        (mipmaps, back_buffers) in (0..8u32, 0..3u32),
    ) -> Request {
        Request { first, long, seventh, flags, caps, caps2, width, height, mipmaps, back_buffers, ..Request::default() }
    }
}

proptest! {
    #![proptest_config(ProptestConfig { cases: 4096, ..ProptestConfig::default() })]

    #[test]
    fn accepted_requests_have_one_kind_and_place(request in requests()) {
        if request.check().is_ok() {
            let kinds = DDSCAPS_OFFSCREENPLAIN | DDSCAPS_TEXTURE | DDSCAPS_PRIMARYSURFACE | DDSCAPS_EXECUTEBUFFER | DDSCAPS_OVERLAY;
            prop_assert!((request.caps & kinds).count_ones() <= 1);
            prop_assert!(!(request.caps(DDSCAPS_SYSTEMMEMORY) && request.caps(DDSCAPS_VIDEOMEMORY)));
            prop_assert!(!request.caps(DDSCAPS_MIPMAP) || request.caps(DDSCAPS_TEXTURE));
            prop_assert!(!request.has(DDSD_BACKBUFFERCOUNT) || request.caps(DDSCAPS_FLIP));
            prop_assert!(!request.caps(DDSCAPS_FLIP) || request.caps(DDSCAPS_COMPLEX));
        }
    }

    /// 通る大きさは 1 から 65535 で、通るキューブマップは正方形で面を持つ。キューブマップでも深さの指定でもない面は、大きさだけで決まる。
    #[test]
    fn sizes_are_words_and_cubes_are_square(request in requests(), sides in (0..0x1_0100u32, 0..0x1_0100u32), square in any::<bool>(), sized in prop::bool::weighted(0.9)) {
        let flags = if sized { request.flags | SIZED } else { request.flags };
        let request = Request { flags, width: sides.0, height: if square { sides.0 } else { sides.1 }, ..request };
        let words = request.has(DDSD_WIDTH) && request.has(DDSD_HEIGHT) && [request.width, request.height].iter().all(|side| (1..=0xFFFF).contains(side));
        let answer = request.sizes();
        prop_assert!(words || answer == Err(Refusal::Params));
        if !request.caps2(DDSCAPS2_CUBEMAP) {
            prop_assert_eq!(answer.is_ok(), words && (!request.has(DDSD_ZBUFFERBITDEPTH) || !request.long && request.caps(DDSCAPS_ZBUFFER)));
        } else if answer.is_ok() {
            prop_assert!(request.width == request.height && request.seventh && request.caps(DDSCAPS_COMPLEX) && request.caps2(DDSCAPS2_FACES));
            prop_assert!(!request.caps(DDSCAPS_OFFSCREENPLAIN | DDSCAPS_FLIP));
        }
        prop_assert!(answer != Err(Refusal::NeedsComplex) || request.caps2(DDSCAPS2_CUBEMAP) && !request.caps(DDSCAPS_COMPLEX));
    }

    #[test]
    fn levels_follow_the_sides(request in requests()) {
        let side = if request.seventh { request.width.max(request.height) } else { request.width.min(request.height) };
        let expected = if !request.caps(DDSCAPS_COMPLEX) { 1 } else if request.has(DDSD_MIPMAPCOUNT) { request.mipmaps } else { levels_of(side) };
        prop_assert_eq!(request.levels(), expected);
    }

    #[test]
    fn the_readers_look_at_their_words(request in requests(), bits in any::<u32>()) {
        prop_assert_eq!(request.caps(bits), request.caps & bits != 0);
        prop_assert_eq!(request.caps2(bits), request.caps2 & bits != 0);
        prop_assert_eq!(request.has(bits), request.flags & bits != 0);
    }

    #[test]
    fn faces_come_from_the_top(faces in any::<u32>()) {
        let found = faces_below(faces);
        prop_assert!(found.is_sorted_by(|upper, lower| upper > lower));
        prop_assert_eq!(found.iter().fold(0, |all, face| all | face), faces & DDSCAPS2_FACES);
        prop_assert_eq!(first_face(faces & DDSCAPS2_FACES), found.last().copied().unwrap_or_default());
    }

    #[test]
    fn video_places_name_one_side(caps in any::<u32>()) {
        let place = video_caps(caps);
        let side = if caps & DDSCAPS_NONLOCALVIDMEM != 0 { DDSCAPS_NONLOCALVIDMEM } else { DDSCAPS_LOCALVIDMEM };
        prop_assert_eq!(place, DDSCAPS_VIDEOMEMORY | side);
    }

    #[test]
    fn roots_keep_no_place(caps in any::<u32>()) {
        let kind = root_kind(caps);
        prop_assert_eq!(kind & PLACES, 0);
        prop_assert!(caps & DDSCAPS_FLIP == 0 || kind & DDSCAPS_FRONTBUFFER != 0);
        prop_assert_eq!(kind & !DDSCAPS_FRONTBUFFER, caps & !PLACES & !DDSCAPS_FRONTBUFFER);
    }

    #[test]
    fn roots_keep_one_face(caps2 in any::<u32>()) {
        let root = root_caps2(caps2);
        prop_assert_eq!(root & DDSCAPS2_MIPMAPSUBLEVEL, 0);
        prop_assert!(root & DDSCAPS2_CUBEMAP == 0 || (root & DDSCAPS2_FACES).count_ones() <= 1);
        prop_assert_eq!(root & !DDSCAPS2_FACES, caps2 & !DDSCAPS2_FACES & !DDSCAPS2_MIPMAPSUBLEVEL);
    }

    #[test]
    fn a_member_holds_one_face_bit(caps2 in any::<u32>(), face in proptest::sample::select(&[0u32, 0x400, 0x800, 0x8000][..])) {
        let made = Member { caps2, face }.face_caps2();
        if face == 0 {
            prop_assert_eq!(made, caps2);
        } else {
            prop_assert_eq!(made & DDSCAPS2_FACES, face);
            prop_assert!(made & DDSCAPS2_CUBEMAP != 0);
        }
    }

    #[test]
    fn a_chain_has_one_front_and_one_back(caps in any::<u32>(), position in 0..5u32) {
        let caps = caps & !DDSCAPS_BACKBUFFER | DDSCAPS_FRONTBUFFER;
        let made = Link { caps, position }.link_caps();
        prop_assert_eq!(made & DDSCAPS_FRONTBUFFER != 0, position == 0);
        prop_assert_eq!(made & DDSCAPS_BACKBUFFER != 0, position == 1);
    }

    #[test]
    fn half_a_size_is_one_flag(flags in any::<u32>()) {
        prop_assert_eq!(half_sized(flags), (flags & DDSD_WIDTH != 0) != (flags & DDSD_HEIGHT != 0));
    }

    #[test]
    fn a_surface_answers_its_own_bits(has in any::<[u32; 4]>(), asked in any::<[u32; 4]>()) {
        let within = [asked[0] & has[0], asked[1] & has[1], asked[2] & has[2], asked[3] & has[3]];
        prop_assert_eq!(answers(Holding { has, asked: within }), within != [0; 4]);
        let all = asked.iter().zip(has).all(|(&want, have)| want | have == have);
        prop_assert_eq!(answers(Holding { has, asked }), all && asked != [0; 4]);
    }
}

#[test]
fn refusals_are_failures() {
    for refusal in [Refusal::Caps, Refusal::Params, Refusal::PixelFormat, Refusal::NoColorKey, Refusal::NoExclusive, Refusal::NoOverlay, Refusal::NeedsComplex, Refusal::NotImplemented] {
        assert!(refusal.code() >= 0x8000_0000);
    }
}

proptest! {
    #[test]
    fn kept_flags_come_from_the_request(flags: u32, format_size in 0..3u32, long: bool) {
        let kept = Kept { flags, format_size };
        let fvf = if format_size == 0 { 0 } else { flags & DDSD_KEPT };
        let created = if long { fvf } else { 0 };
        prop_assert_eq!(kept.created(long), created);
        let searched = fvf | flags & DDSD_TEXTURESTAGE;
        prop_assert_eq!(kept.searched(), searched);
    }

    #[test]
    fn faces_need_a_cube_map(caps2: u32) {
        let faces = cube_faces(caps2);
        let within = faces & !DDSCAPS2_FACES;
        prop_assert_eq!(within, 0);
        prop_assert_eq!(cube_faces(caps2 & !DDSCAPS2_CUBEMAP), 0);
        let all = cube_faces(caps2 | DDSCAPS2_CUBEMAP);
        prop_assert_eq!(all, caps2 & DDSCAPS2_FACES);
    }

    #[test]
    fn deeper_levels_count_fewer(levels in 0..20u32, level in 0..20u32) {
        let left = Level { levels, level }.left();
        prop_assert_eq!(left.is_some(), level <= levels);
        let whole = left.map(|left| left.wrapping_add(level));
        prop_assert_eq!(whole, (level <= levels).then_some(levels));
    }
}
