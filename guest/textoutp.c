/*
 * UTF-16 の文字列の描画 (ExtTextOutW と TextOutW) の答え・最後のエラー・画素・現在の位置を、文字ごとに幅の違う MS P ゴシックと、太字にした MS UI Gothic の面で読むゲスト。
 */
#include "textoutall.h"

void entry(void) {
    static const struct shown fonts[] = {
        {"pgothic", "MS PGothic", -12, 400, 128}, {"ui.bold", "MS UI Gothic", -26, 700, 128},
    };
    int i;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    readied();
    for (i = 0; i < 2; i++) {
        chosen(&fonts[i], drawn);
    }
    ExitProcess(42);
}
