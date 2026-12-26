/*
 * ゲームの作った流れ (IStream) の PNG の画素の写しで、流れの読みと移動が失敗するときの測定。答え、呼び出し、写した画素と、
 * 次の写しが初めから読むことを書く。
 */
#include "wicpixels.h"

static void measured(const char *name, DWORD size, DWORD first) {
    void *decoder = NULL, *frame;
    DWORD k;
    for (k = first; k <= first + 2; k++) {
        put(name);
        put(" failread");
        num(k);
        put("\r\n");
        frame = opened(size, &decoder);
        fail_read = k;
        rows(frame, 0, HIGH);
        rows(frame, 0, HIGH);
        closed(frame, decoder);
        put(name);
        put(" failseek");
        num(k);
        put("\r\n");
        frame = opened(size, &decoder);
        fail_seek = k;
        rows(frame, 0, HIGH);
        rows(frame, 0, HIGH);
        closed(frame, decoder);
    }
}

void entry(void) {
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    wic = factory();
    measured("one", build(60000, 0), 1);
    measured("many", build(7000, 0), 3);
    ExitProcess(42);
}
