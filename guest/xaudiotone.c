/*
 * XAudio2 (2.9) で guest/xaudiomix.h の初めの HEAD_SCENES 場面を順に鳴らすゲスト。sake の試験は、ホストへ渡った音を、Windows が混ぜた標本
 * (guest/xaudiomix.golden) と比べる。
 */
#include "xaudiotone.h"

void entry(void) {
    play_scenes("xaudiotone", 0, HEAD_SCENES);
    ExitProcess(42);
}
