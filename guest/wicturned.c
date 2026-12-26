/* 向きを変えた写しを持つ源の上の向きの変換の呼び出し順・引数・失敗 (CI の windows-2025 で測った)。 */
#include "wicturned.h"

void entry(void) {
    static const WICRECT part = {1, 2, 3, 2}, outside = {12, 18, 4, 4}, empty = {0, 0, 0, 0}, negative = {0, 0, -1, 2};
    DWORD k, turn;
    void *made, *palette = NULL;
    GUID got;
    DWORD dpi[4] = {0, 0, 0, 0};
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    source.table = source2_table;
    transform.table = transform_table;
    wic = factory();
    wide = WIDE;
    high = HIGH;
    CALL1(wic, NEW_PALETTE, &palette);
    for (turn = 0; turn < 2; turn++) {
        can_turn = 0xffffffffu;
        start(F_BGR24);
        put("args"); said("turn", turn);
        made = opened(turn);
        put("res"); told("resolution", CALL2(made, 5, &dpi[0], &dpi[2])); said("x", dpi[1]); said("y", dpi[3]); ended();
        put("pal"); told("palette", CALL1(made, 6, palette)); ended();
        put("fmt"); told("format", CALL1(made, 4, &got)); ended();
        tried(made, "null rect", NULL, 100, 4096, pixels);
        tried(made, "part", &part, 100, 4096, pixels);
        tried(made, "outside", &outside, 100, 4096, pixels);
        tried(made, "empty", &empty, 100, 4096, pixels);
        tried(made, "negative", &negative, 100, 4096, pixels);
        tried(made, "narrow", &part, 1, 4096, pixels);
        tried(made, "short", &part, 100, 10, pixels);
        tried(made, "null out", &part, 100, 4096, NULL);
        copy_answer = ODD;
        tried(made, "copy fails", &part, 100, 4096, pixels);
        copy_answer = 1;
        tried(made, "copy false", &part, 100, 4096, pixels);
        copy_answer = 0;
        fail_at = FORMATTED;
        tried(made, "format fails", &part, 100, 4096, pixels);
        fail_at = NEVER;
        format_at = F_BGRA;
        tried(made, "format changed", &part, 100, 4096, pixels);
        closed(made);
    }
    for (turn = 0; turn < 2; turn++) {
        for (k = 0; k < 5; k++) {
            start(F_BGR24);
            can_turn = 0xffffffffu;
            supports_answer = 0;
            put("fail"); said("turn", turn); said("k", k);
            if (k == 0) supports_answer = ODD;
            if (k == 1) supports_answer = 1;
            if (k == 2) { fail_at = SIZED; }
            if (k == 3) { fail_at = FORMATTED; }
            if (k == 4) { can_turn = 0; fail_at = SIZED; }
            made = opened(turn);
            fail_at = NEVER;
            supports_answer = 0;
            tried(made, "after", &part, 100, 4096, pixels);
            put("again"); told("in", CALL2(made, 8, &source, turn)); said("refs", refs); ended();
            closed(made);
        }
    }
    RELEASE(palette);
    RELEASE(wic);
    ExitProcess(42);
}
