/*
 * ゲームの作った流れ (IStream) の PNG の画素の写し (CopyPixels) の測定: 写しごとの流れへの呼び出しの順と大きさ、答え、写した
 * 画素、流れの位置を書く。行を一つずつ写すとき、上の行へ戻るとき、全体を二度写すときを書く。
 */
#include "wicpixels.h"

static void measured(const char *name, DWORD size) {
    void *decoder = NULL, *frame;
    int y;
    put(name);
    put(" rows\r\n");
    frame = opened(size, &decoder);
    for (y = 0; y < HIGH; y += 7) {
        rows(frame, y, 1);
    }
    rows(frame, 0, 1);
    rows(frame, 50, 1);
    rows(frame, 30, 10);
    rows(frame, 39, 1);
    rows(frame, 40, 1);
    rows(frame, 38, 2);
    rows(frame, 41, HIGH - 41);
    closed(frame, decoder);
    put(name);
    put(" all\r\n");
    frame = opened(size, &decoder);
    rows(frame, 0, HIGH);
    rows(frame, 0, HIGH);
    closed(frame, decoder);
}

void entry(void) {
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    wic = factory();
    measured("one", build(60000, 0));
    measured("many", build(7000, 0));
    measured("laced", build(7000, 1));
    ExitProcess(42);
}
