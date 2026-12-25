/*
 * XAudio2 (2.9) で guest/xaudiosub.h の初めの HEAD_BUSES 場面を順に鳴らすゲスト。sake の試験は、ホストへ渡った音を、Windows が混ぜた標本
 * (guest/xaudiosub.golden) と比べる。
 */
#include "xaudiosub.h"

void entry(void) {
    play_buses("xaudiobus", 0, HEAD_BUSES);
    ExitProcess(42);
}
