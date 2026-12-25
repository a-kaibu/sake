/*
 * xaudiofilter の続きの場面を順に鳴らすゲスト。
 */
#include "xaudiofmix.h"

void entry(void) {
    play_filtered("xaudiofiltail", HEAD_FILTERED, FILTERED);
    ExitProcess(42);
}
