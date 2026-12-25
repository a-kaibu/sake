/*
 * 頂点ごとに違う深度・テクスチャの座標・rhw・鏡面の色・霧を、ソフトウェアの装置が三角形・線・点の中でどう混ぜるか。
 */
#include "d3d7mix.h"

int _fltused = 0;

void entry(void) {
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("d3d7slope: start\r\n");
    soft_begin();
    mixes();
    soft_end();
    put("d3d7slope: exit\r\n");
    ExitProcess(42);
}
