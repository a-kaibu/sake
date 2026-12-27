//! エンジンの性質: でたらめな順の頼みと拍を、小さな模型と一歩ずつ突き合わせる。

#[cfg(test)]
mod acts;
#[cfg(test)]
mod graph;
#[cfg(test)]
mod model;
#[cfg(test)]
mod passes;
#[cfg(test)]
mod perform;
#[cfg(test)]
mod script;

#[cfg(test)]
mod engine {
    use proptest::prelude::*;
    use sake_save::{read, write};
    use sake_xaudio2_core::engine::Caller;
    use super::model::{Pair, lost};
    use super::script::{Line, script};

    proptest! {
        /// どんな順の頼みでも、知らせ・使う標本・音量・眠るかどうかは模型と同じ。拍の間のどこで保存しても続けられる。
        #[test]
        fn random_calls_follow_the_model(script in script()) {
            let Some(mut pair) = Pair::new() else { return Err(lost("主の声")) };
            for line in script.iter().chain(std::iter::repeat_n(&Line::Pass(0), 4)) {
                match line {
                    Line::Main(action) => pair.perform(action, Caller::Other)?,
                    Line::Inside(action) => pair.inside.push_back(action.clone()),
                    Line::Pass(wait) => pair.drive(*wait)?,
                }
                pair.look()?;
                let saved = write(&pair.engine);
                let Ok(opened) = read(&saved) else { return Err(lost("開けない保存")) };
                pair.engine = opened;
            }
        }
    }
}
