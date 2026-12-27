/*
 * XAudio2 (2.9) の周波数の変換の後の標本を書くゲスト: 整数の形式と 4 チャンネルの声。
 */
#include "xaudiorate.h"

static const SCENE rated[] = {
    SCENE_OF("quad.cd", quad_cd, rate_all_steps),
    SCENE_OF("quad.eight", quad_low, rate_all_steps),
    SCENE_OF("bytes.cd", bytes_cd, rate_all_steps),
    SCENE_OF("packed.cd", packed_cd, rate_all_steps),
    SCENE_OF("whole.cd", whole_cd, rate_all_steps),
    SCENE_OF("mono.cd", mono_cd, rate_all_steps),
    SCENE_OF("mono.eight", mono_eight, rate_all_steps),
};

void entry(void) {
    rate_run("xaudioratepcm", rated, sizeof rated / sizeof rated[0]);
    ExitProcess(42);
}
