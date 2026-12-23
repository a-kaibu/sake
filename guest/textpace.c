/*
 * 文字列の描画の、文字ごとの進みの列と縦の進みと文字の間隔の組が決める画素と現在の位置を、メモリのフォントと MS ゴシックの面で読むゲスト。
 */
#include "textpaceall.h"

void entry(void) {
    static const struct shown fonts[] = {
        {"memory", "Kikizake 7e471000", -20, 400, 0}, {"gothic", "MS Gothic", -16, 400, 128},
    };
    int i;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    readied();
    for (i = 0; i < 2; i++) {
        chosen(&fonts[i], paced);
    }
    ExitProcess(42);
}
