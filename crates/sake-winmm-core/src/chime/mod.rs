//! PlaySound と sndPlaySound の規則 (guest/playsound.golden)。一つのプロセスで鳴る音は一つで、次に鳴らせる音が読めたときに止まる。

pub mod calls;
pub mod flags;
pub mod ring;
