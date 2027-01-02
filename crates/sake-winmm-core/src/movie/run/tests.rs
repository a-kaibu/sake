//! 動画の装置への命令。

use proptest::prelude::*;
use sake_host::HostPath;

use super::*;
use crate::movie::Movie;
use crate::movie::motion::Replay;

const CLIP: &[u8] = include_bytes!("../../../../../guest/mpegdec/clip.mpg");

proptest! {
    #![proptest_config(ProptestConfig::with_cases(8))]

    #[test]
    fn prop_movie_commands_act_on_the_device(id in 1_u32..20, audible: bool, width in 1_u32..400) {
        let mut movies = Movies { player: Some(Device::new(id, HostPath::new(Vec::new()).folded(), Movie::open(CLIP).expect("動画"))), ..Movies::default() };
        let world = World { now: Instant::ZERO, audible };
        let mut effects = Effects::default();
        let size = player(&mut movies).map(|device| device.movie.size());
        let size = size.expect("装置");
        let full = sake_geom::Size { width: u32::from(size.width()), height: u32::from(size.height()) };
        let play = MovieCommand::Play { asked: Replay { from: false, notify: false }, callback: Hwnd(2) };
        prop_assert_eq!(run(&mut movies, play, world, &mut effects), Err(refused(MciCase::MovieWithoutWindow)));
        let narrow = Some(sake_geom::Size { width, ..full });
        prop_assert_eq!(aimable(&mut movies, narrow).is_ok(), narrow == Some(full));
        prop_assert!(aimable(&mut movies, Some(full)).is_ok());
        player(&mut movies).expect("装置").stage = Some(Stage { target: Hwnd(2), screen: Hwnd(3) });
        prop_assert_eq!(aimable(&mut movies, Some(full)), Err(refused(MciCase::SecondMovieWindow)));
        prop_assert_eq!(run(&mut movies, MovieCommand::Put([0, 0, full.width, full.height]), world, &mut effects), Ok(Outcome::Succeeded(WinError::SUCCESS)));
        prop_assert_eq!(run(&mut movies, MovieCommand::Where, world, &mut effects), Ok(Outcome::Rectangle([0, 0, full.width, full.height])));
        prop_assert_eq!(run(&mut movies, play, world, &mut effects), Ok(Outcome::Show(Hwnd(2))));
        prop_assert_eq!(run(&mut movies, MovieCommand::Stop { notify: None }, world, &mut effects), Ok(Outcome::Succeeded(WinError::SXS_KEY_NOT_FOUND)));
        prop_assert_eq!(run(&mut movies, MovieCommand::Close, world, &mut effects), Ok(Outcome::Close(Some(Stage { target: Hwnd(2), screen: Hwnd(3) }))));
        prop_assert_eq!(movies.closed, Some(id));
        prop_assert_eq!(advance(&mut movies, world.now, &mut effects), Ok(None));
        prop_assert!(run(&mut movies, MovieCommand::Where, world, &mut effects).is_err());
    }
}
