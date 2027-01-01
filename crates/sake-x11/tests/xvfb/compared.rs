//! 比較の台本と補助の集まり。

mod basics;
mod configure;
mod controls;
mod measure;
mod movement;
mod events;
mod focus;
mod fonts;
mod grabs;
mod input;
mod manage;
mod outlines;
mod pictures;
mod pixmaps;
mod windows;
mod random;
mod script;
mod talk;
mod target;

use self::script::*;
use self::talk::*;
use self::target::*;
use self::configure::configure;
use self::pixmaps::pixmap;
use self::random::Dice;
