/*
 * UTF-16 の文字列の描画 (ExtTextOutW と TextOutW) の答え・最後のエラー・画素・現在の位置を、MS ゴシックの面で読むゲスト。
 */
#include "textoutall.h"

void entry(void) {
    static const struct shown fonts[] = {
        {"gothic", "MS Gothic", -16, 400, 128}, {"gothic.ansi", "MS Gothic", -24, 400, 0},
    };
    int i;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    readied();
    for (i = 0; i < 2; i++) {
        chosen(&fonts[i], drawn);
    }
    ExitProcess(42);
}
