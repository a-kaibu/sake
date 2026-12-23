/*
 * UTF-16 の文字列の描画 (ExtTextOutW と TextOutW) の答え・最後のエラー・画素・現在の位置を、メモリのフォントと、DC でないハンドルで読むゲスト。
 */
#include "textoutall.h"

void entry(void) {
    static const struct shown fonts[] = {{"memory", "Kikizake 7e471000", -20, 400, 0}, {"memory.sjis", "Kikizake 7e471000", 24, 700, 128}};
    int i;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    readied();
    chosen(&fonts[0], drawn);
    chosen(&fonts[1], drawn);
    put("# no dc\r\n");
    for (i = 0; i < 2; i++) {
        const HDC none = i ? (HDC)GetStockObject(WHITE_BRUSH) : NULL;
        ANSWER("ext", ExtTextOutW(none, 5, 4, 0, NULL, plain, 4, NULL));
        ANSWER("ext.kana", ExtTextOutW(none, 5, 4, 0, NULL, kana, 4, NULL));
        ANSWER("ext.empty", ExtTextOutW(none, 5, 4, 0, NULL, plain, 0, NULL));
        ANSWER("textout", TextOutW(none, 5, 4, plain, 4));
        ANSWER("textout.kana", TextOutW(none, 5, 4, kana, 4));
        ANSWER("textout.empty", TextOutW(none, 5, 4, plain, 0));
    }
    ExitProcess(42);
}
