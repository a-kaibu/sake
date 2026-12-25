/*
 * XAudio2 (2.9) で guest/xaudiofmix.h の初めの HEAD_FILTERED 場面を順に鳴らすゲスト。sake の試験は、ホストへ渡った音を、Windows が混ぜた標本
 * (guest/xaudiofmix.golden) と比べる。
 */
#include "xaudiofmix.h"

void entry(void) {
    play_filtered("xaudiofilter", 0, HEAD_FILTERED);
    ExitProcess(42);
}
