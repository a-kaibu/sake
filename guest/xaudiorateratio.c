/*
 * XAudio2 (2.9) の周波数の変換の後の標本を書くゲスト: 比の端と切り替え。
 */
#include "xaudiorate.h"

static const SCENE rated[] = {
    SCENE_OF("fast", fast, rate_all_steps),
    SCENE_OF("triple", triple, rate_all_steps),
    SCENE_OF("crawl", crawl, rate_all_steps),
    SCENE_OF("late.same", same, rate_turned_steps),
    SCENE_OF("back.half", same, rate_back_half_steps),
    SCENE_OF("back.double", same, rate_back_double_steps),
    SCENE_OF("back.float", same_float, rate_turned_steps),
};

void entry(void) {
    rate_run("xaudiorateratio", rated, sizeof rated / sizeof rated[0]);
    ExitProcess(42);
}
