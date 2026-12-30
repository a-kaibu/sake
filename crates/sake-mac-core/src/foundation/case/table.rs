//! `table.tsv` から作った表 (build.rs)。

use super::{Many, Run};

include!(concat!(env!("OUT_DIR"), "/case_table.rs"));
