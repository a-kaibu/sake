//! 呼び出しの順の決まりの性質と、方法の試験で共通の物。

use std::num::NonZeroU32;

use kome::{InstanceId, ProcessId};
use proptest::prelude::*;
use sake_image::{Size, jpeg_write, png_write};
use sake_ordered::BTreeMap;
use sake_winapi::args::{ComObject, EnumNumber};
use sake_winapi::guest::Guest;
use sake_winapi::step::{Answer, Halt};

use super::*;
use super::options::Settings;
use crate::object::{Face, Object};
use crate::refusal::code;
use crate::source::Objects;

/// 工場の番地。
pub(super) const FACTORY: u32 = 0x100;
/// エンコーダーの番地。
pub(super) const ENCODER: u32 = 0x200;
/// 絵の番地。
pub(super) const FRAME: u32 = 0x300;

/// 工場と、状態が `encoding` のエンコーダーと、その絵のある表。
pub(super) fn table(encoding: Encoding) -> Objects {
    let mut objects = Objects::default();
    objects.insert(Face::Factory, FACTORY, Object::Factory);
    objects.insert(Face::Encoder, ENCODER, Object::Encoder(Box::new(encoding)));
    objects.insert(Face::EncodeFrame, FRAME, Object::EncodeFrame(FrameId { encoder: ENCODER, number: 0 }));
    objects
}

/// 流れへ書いていて、絵が `frame` のエンコーダー。
pub(super) fn writing(frame: Option<Stage>) -> Encoding {
    Encoding { setup: Setup::Writing(Tap::Inner(0)), frame, ..Encoding::default() }
}

/// 試験のプロセスから見た `memory` と物の表を貸す状態。
pub(super) fn lent<'a>(objects: &'a mut Objects, memory: &'a mut BTreeMap<u32, u8>) -> calls::State<'a> {
    let guest = Guest::new(memory, ProcessId::saved(1, NonZeroU32::MIN, InstanceId::new(1)));
    calls::State { objects, guest, word: sake_winapi::word::Word::Narrow }
}

/// `at` からの `len` バイトを 0xcc で埋めたメモリ。
pub(super) fn blank(at: u32, len: u32) -> BTreeMap<u32, u8> {
    (0..len).map(|offset| (at.wrapping_add(offset), 0xcc)).collect()
}

/// `answer` が戻り値 `value` か。
pub(super) fn answers(answer: &Result<Answer, Halt>, value: u32) -> bool {
    matches!(answer, Ok(answer) if *answer == Answer::new(value))
}

/// `answer` が `refusal` の失敗か。
pub(super) fn refuses(answer: &Result<Answer, Halt>, refusal: Refusal) -> bool {
    answers(answer, code(refusal))
}

proptest! {
    #[test]
    fn calls_are_refused_out_of_order(width in 1_u32..9, height in 1_u32..9) {
        let mut encoding = Encoding::default();
        prop_assert_eq!(encoding.sink(), Err(Refusal::NotInitialized));
        prop_assert_eq!(encoding.room_for_frame(), Err(Refusal::NotInitialized));
        prop_assert_eq!(encoding.commit(), Err(Refusal::NotInitialized));
        prop_assert_eq!(encoding.stage().map(|_| ()), Err(Refusal::NotInitialized));
        encoding.setup = Setup::Writing(Tap::Inner(0));
        prop_assert_eq!(encoding.room_for_frame(), Ok(()));
        prop_assert_eq!(encoding.commit(), Err(Refusal::FrameMissing));
        encoding.frame = Some(Stage::Blank);
        prop_assert_eq!(encoding.room_for_frame(), Err(Refusal::WrongState));
        prop_assert_eq!(encoding.commit(), Err(Refusal::WrongState));
        let stage = kept(encoding.stage())?;
        prop_assert_eq!(stage.draft().map(|_| ()), Err(Refusal::NotInitialized));
        prop_assert_eq!(stage.commit(), Err(Refusal::WrongState));
        prop_assert_eq!(stage.open(options::Settings::default(), sake_image::jpeg_write::Custom::default()), Ok(()));
        prop_assert_eq!(stage.open(options::Settings::default(), sake_image::jpeg_write::Custom::default()), Err(Refusal::WrongState));
        kept(stage.draft())?.size = Some(Size { width, height });
        kept(stage.draft())?.written = height;
        prop_assert_eq!(stage.commit(), Ok(()));
        prop_assert_eq!(stage.draft().map(|_| ()), Err(Refusal::WrongState));
        prop_assert_eq!(encoding.room_for_frame(), Err(Refusal::UnsupportedOperation));
        prop_assert_eq!(encoding.commit(), Ok(None));
        prop_assert_eq!(encoding.commit(), Err(Refusal::WrongState));
        prop_assert_eq!(encoding.stage().map(|_| ()), Err(Refusal::WrongState));
    }

    #[test]
    fn a_refused_cache_option_spoils_the_encoder(stream in 1_u32.., cache in any::<u32>()) {
        let mut encoding = Encoding::default();
        prop_assert_eq!(encoding.admit(ComObject(0), EnumNumber(cache)), Err(Refusal::InvalidArgument));
        if cache == 2 {
            prop_assert_eq!(encoding.admit(ComObject(stream), EnumNumber(cache)), Ok(()));
        } else {
            prop_assert_eq!(encoding.admit(ComObject(stream), EnumNumber(cache)), Err(Refusal::UnsupportedOperation));
            prop_assert_eq!(encoding.admit(ComObject(stream), EnumNumber(2)), Err(Refusal::InvalidArgument));
        }
        prop_assert_eq!(writing(None).admit(ComObject(stream), EnumNumber(cache)), Err(Refusal::WrongState));
    }

    #[test]
    fn a_frame_commits_once_its_lines_are_written(height in 1_u32..40, written in 0_u32..40) {
        let draft = Draft { size: Some(Size { width: 1, height }), written, ..Draft::default() };
        let mut stage = Stage::Open(draft);
        let expected = if written < height { Err(Refusal::UnexpectedSize) } else { Ok(()) };
        prop_assert_eq!(stage.commit(), expected);
        prop_assert_eq!(Stage::Open(Draft::default()).commit(), Ok(()));
    }

    #[test]
    fn written_lines_freeze_the_picture(written in any::<u32>()) {
        let mut draft = Draft { written, ..Draft::default() };
        prop_assert_eq!(draft.unwritten().is_ok(), written == 0);
    }
}

/// 拒みを試験の失敗にする。
pub(super) fn kept<T>(result: Result<T, Refusal>) -> Result<T, TestCaseError> {
    result.map_err(|refusal| TestCaseError::fail(format!("{refusal:?}")))
}

proptest::proptest! {
    /// 辺の上限いっぱいの絵を、その入れ物の書き手が受け取る。
    #[test]
    fn the_largest_side_is_taken_by_the_writer(short in 1_u32..4) {
        let png = png_write::Header { width: Container::Png.largest_side(), height: short, sample: png_write::Sample::Gray8, per_metre: None, colors: &[], filtering: png_write::Filtering::Adaptive, scan: png_write::Scan::Progressive };
        proptest::prop_assert!(png_write::Writer::new(&png).is_some());
        let jpeg = jpeg_write::Header { width: Container::Jpeg.largest_side(), height: short, pixels: jpeg_write::Pixels::Gray, jfif: None, quality: jpeg_write::Quality::default(), sampling: jpeg_write::Sampling::default() };
        proptest::prop_assert!(jpeg_write::Writer::new(&jpeg, &jpeg_write::Custom::default()).is_ok());
    }

    /// 行を渡し終えた書き手を閉じると、一度に作るファイルと同じになる。
    #[test]
    fn a_finished_coder_completes_the_file(width in 1_u32..20, height in 1_u32..20, level: u8) {
        let header = jpeg_write::Header { width, height, pixels: jpeg_write::Pixels::Gray, jfif: Some([1, 2]), quality: jpeg_write::Quality::default(), sampling: jpeg_write::Sampling::default() };
        let rows = vec![level; sake_num::host_len(width.saturating_mul(height))];
        let mut writer = jpeg_write::Writer::new(&header, &jpeg_write::Custom::default()).map_err(|_| proptest::test_runner::TestCaseError::fail("header"))?;
        let mut file = writer.rows(&rows).map_err(|_| proptest::test_runner::TestCaseError::fail("rows"))?;
        file.extend(Coder::Jpeg(Box::new(writer)).finish().ok_or_else(|| proptest::test_runner::TestCaseError::fail("finish"))?);
        proptest::prop_assert_eq!(Some(file), jpeg_write::file(&header, &jpeg_write::Custom::default(), &rows).ok());
    }
}

proptest::proptest! {
    /// 書き手の無い PNG と GIF の絵だけが、書き始めを知らせる。
    #[test]
    fn only_a_new_png_announces_its_rows(asked: [u8; 16]) {
        let told = [(Container::Bmp, None), (Container::Png, Some(asking::Notice::Rows)), (Container::Jpeg, None), (Container::Gif, Some(asking::Notice::GifRows))];
        for (container, notice) in told {
            let draft = Draft { pixel: Some(Chosen::negotiated(container, asked)), ..Draft::default() };
            proptest::prop_assert_eq!(draft.announces(), notice);
        }
        proptest::prop_assert_eq!(Draft::default().announces(), None);
    }

    /// GIF は Commit した絵の後に何枚でも絵を作れ、エンコーダーの Commit は見出しを書いた時だけ終わりの印を返し、その後も絵を作れる。
    #[test]
    fn a_gif_takes_frame_after_frame(count in 1_u32..5, headed: bool) {
        let mut encoding = Encoding { container: Container::Gif, ..writing(None) };
        for number in 1..=count {
            proptest::prop_assert_eq!(encoding.room_for_frame(), Ok(()));
            proptest::prop_assert_eq!(encoding.adopt(), number);
            proptest::prop_assert_eq!(encoding.room_for_frame(), Err(Refusal::WrongState));
            proptest::prop_assert!(encoding.feeding().is_err());
            proptest::prop_assert_eq!(encoding.stage().and_then(|stage| stage.open(Settings::default(), jpeg_write::Custom::default())), Ok(()));
            proptest::prop_assert!(encoding.feeding().is_ok());
            proptest::prop_assert_eq!(encoding.stage().and_then(Stage::commit), Ok(()));
            proptest::prop_assert_eq!(encoding.pixels(), None);
        }
        if headed {
            let mut draft = Draft { size: Some(Size { width: 1, height: 1 }), colors: vec![0, 1], ..Draft::default() };
            proptest::prop_assert!(gif::fed(&mut draft, &mut encoding.gif, &[0]).is_ok());
        }
        proptest::prop_assert_eq!(encoding.commit(), Ok(headed.then(|| vec![sake_image::gif_write::TRAILER])));
        encoding.closed();
        proptest::prop_assert_eq!(encoding.commit(), Err(Refusal::WrongState));
        proptest::prop_assert_eq!(encoding.room_for_frame(), Ok(()));
        proptest::prop_assert!(encoding.stage().is_ok());
    }
}

proptest::proptest! {
    /// V5 の見出しを頼んだ 32bppBGRA の BMP だけが、見出しを広げる。
    #[test]
    fn only_a_bgra_bitmap_widens_its_header(asked: [u8; 16], v5: bool) {
        let settings = options::Settings { v5, ..options::Settings::default() };
        let draft = Draft { settings, ..Draft::default() };
        let Chosen::Bmp(pixel) = Chosen::negotiated(Container::Bmp, asked) else { return Err(TestCaseError::fail("not a bitmap")) };
        let head = bmp::headed(Size { width: 1, height: 1 }, pixel, ([0, 0], draft.heading()), &[]).ok().map(|(layout, _)| layout.offset);
        let wide = v5 && pixel == Pixel::Bgra32;
        proptest::prop_assert_eq!(head.is_some_and(|offset| offset == 150), wide);
    }
}

proptest::proptest! {
    /// 最後に作った絵だけが、エンコーダーの絵の段階を持つ。後の絵を作られた絵は WRONGSTATE。
    #[test]
    fn only_the_last_frame_is_open(frames in 0_u32..5) {
        let mut objects = table(Encoding { frames, ..writing(Some(Stage::Blank)) });
        let mut memory = BTreeMap::new();
        let mut state = lent(&mut objects, &mut memory);
        let mut owned = state.owner(FRAME).map_err(|_| TestCaseError::fail("frame"))?;
        proptest::prop_assert_eq!(owned.stale(), frames != 0);
        proptest::prop_assert_eq!(owned.stage().map(|_| ()), if frames == 0 { Ok(()) } else { Err(Refusal::WrongState) });
    }
}
