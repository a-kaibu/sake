/*
 * xaudiobus の続きの場面を順に鳴らすゲスト。
 */
#include "xaudiosub.h"

void entry(void) {
    play_buses("xaudiobustail", HEAD_BUSES, BUSES);
    ExitProcess(42);
}
