/*
 * 文字列の描画の、文字ごとの進みの列と縦の進みと文字の間隔の組が決める画素と現在の位置を、文字ごとに幅の違う、太字にした MS UI Gothic の面で読むゲスト。
 */
#include "textpaceall.h"

void entry(void) {
    static const struct shown font = {"ui.bold", "MS UI Gothic", -26, 700, 128};
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    readied();
    chosen(&font, paced);
    ExitProcess(42);
}
