/*
 * XAudio2 (2.9) の周波数の変換の後の標本を書くゲスト: 単精度の声。
 */
#include "xaudiorate.h"

static const SCENE rated[] = {
    SCENE_OF("float.cd", float_cd, rate_all_steps),
    SCENE_OF("float.eight", float_eight, rate_all_steps),
    SCENE_OF("float.odd", float_odd, rate_all_steps),
    SCENE_OF("float.mono", float_mono, rate_all_steps),
};

void entry(void) {
    rate_run("xaudioratefloat", rated, sizeof rated / sizeof rated[0]);
    ExitProcess(42);
}
