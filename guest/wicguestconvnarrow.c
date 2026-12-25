/*
 * ゲストの作った源の上の形式の変換器の測定: 16 ビット以下の源の、形式の組ごとの、源への要求の順と答えと画素、矩形と置き場の確かめ。
 */
#include "wicsource.h"
#include "wicconvsource.h"

void entry(void) {
    static const DWORD from[] = {F_BGR565, F_BW, F_IDX4};
    static const DWORD to[] = {F_GRAY8, F_BGR24, F_BGRA, F_BGR565, F_BW};
    static const WICRECT out_of = {12, 18, 2, 2};
    static const WICRECT odd_rects[] = {{0, 0, 0, 2}, {-1, 0, 2, 2}, {0, 0, 2, 0}, {0, 0, 2, -2}, {0, 0, -2, 2}, {0, 0, 0x7fffffff, 1}, {0, 0, 2, 0x7fffffff}};
    DWORD i, j;
    void *made, *palette = NULL, *given = NULL;
    HRESULT hr;
    start();
    CALL1(wic, NEW_PALETTE, &palette);
    CALL1(wic, NEW_PALETTE, &given);
    CALL2(given, PALETTE_PREDEFINED, 3, 0);
    for (i = 0; i < 3; i++) {
        format_at = from[i];
        for (j = 0; j < 5; j++) {
            refs = 1;
            put(formats[from[i]].name);
            say(formats[to[j]].name);
            made = converted(&formats[to[j]].guid, 0, NULL, 0, 0, &hr);
            told("made", hr);
            refed();
            facts(made, palette);
            copies(made);
            if (j == 0 || j == 4) {
                copied(made, &out_of, 100, 1024);
                for (hr = 0; hr < (HRESULT)(sizeof odd_rects / sizeof *odd_rects); hr++) {
                    copied(made, &odd_rects[hr], 100, 1024);
                }
                copied(made, &part, 1, 1024);
                copied(made, &part, 0, 1024);
                copied(made, &part, 100, 511);
                copied(made, &part, 100, 510);
                copied(made, &part, 100, 20);
                put(" ");
                told("null out", CALL4(made, COPY_PIXELS, &part, 100, 1024, NULL));
                ended();
            }
            freed(made);
        }
        refs = 1;
        put(formats[from[i]].name);
        say("idx8 given");
        made = converted(&formats[F_IDX8].guid, 0, given, 0, 0, &hr);
        told("made", hr);
        refed();
        facts(made, palette);
        copied(made, NULL, 128, 4096);
        freed(made);
    }
    RELEASE(palette);
    RELEASE(given);
    RELEASE(wic);
    ExitProcess(42);
}
