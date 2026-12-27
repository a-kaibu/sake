/*
 * XAudio2 (2.9) の周波数の変換の後の標本を書くゲスト: 区切れたバッファと、切れた入力と、止めた声。
 */
#include "xaudiorate.h"

static const SCENE rated[] = {
    SCENE_OF("short.cd", cd, rate_pieces_steps),
    SCENE_OF("short.low", low, rate_pieces_steps),
    SCENE_OF("hungry.cd", cd, rate_starved_steps),
    SCENE_OF("hungry.low", low, rate_starved_steps),
    SCENE_OF("paused.cd", cd, rate_halted_steps),
    SCENE_OF("paused.low", low, rate_halted_steps),
};

void entry(void) {
    rate_run("xaudioratequeue", rated, sizeof rated / sizeof rated[0]);
    ExitProcess(42);
}
