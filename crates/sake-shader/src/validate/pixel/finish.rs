//! ピクセルシェーダーの終わりの決まり。

use super::*;

/// 使える標本の命令。
const MOST_SAMPLES: u32 = 32;

impl Pixel20 {
    /// 終わりの決まり。
    ///
    /// # 契約
    /// - 後: 色を書いていないか、枠の数の限りを超えればその誤り @test(sake::guests d3d9rule::the_default_host_matches_windows)
    pub(in super::super) fn finish(&self) -> Step {
        let (arithmetic, samples, target) = (self.arithmetic, self.samples, self.profile.target());
        let most = self.profile.most_arithmetic();
        let rule = |broken: bool, fault: Fault| if broken { vec![fault] } else { Vec::new() };
        let output = rule(!self.output, Fault::shader(0x195, "Pixel shader must minimally write to oC0 (with a mov instruction).".to_owned()));
        let long = rule(arithmetic > most, Fault::limit(Place::Shader, 0x260, format!("Compiled shader code uses too many arithmetic instruction slots ({arithmetic}). Max. allowed by the target ({target}) is {most}.")));
        if self.profile == Profile::Two {
            let sampled = rule(samples > MOST_SAMPLES, Fault::limit(Place::Shader, 0xE9, format!("Compiled shader code has has many operations that use the texture unit ({samples}). Max. allowed by the target ({target}) is {MOST_SAMPLES}.")));
            return Step::gather(vec![output, long, sampled]);
        }
        let all = arithmetic.saturating_add(samples);
        // ps_2_x の標本だけの限りは測っていない。
        if samples > MOST_SAMPLES || (all > most && arithmetic <= most) {
            return Step::Unmeasured;
        }
        let mut long = long;
        long.extend(rule(all > most, Fault::limit(Place::Shader, 0x261, format!("Compiled shader code uses too many instruction slots ({all}). Max. allowed by the target ({target}) is {most}."))));
        Step::gather(vec![output, long])
    }
}
