/*
 * ゲストの作った源 (IWICBitmapSource) の上の大きさの変換の測定: 形式ごとの呼ぶ順、初期化の途中の失敗、引数の拒み。
 */
#include "wicscalesource.h"

static void formats_each(void) {
    DWORD i;
    for (i = 0; i < FORMATS; i++) {
        void *made = made_of(i, 1, 7, 10);
        facts(made);
        part(made, 1, 2, 2, 2, 100);
        part(made, 4, 2, 2, 2, 100);
        part(made, 0, 0, 7, 10, 100);
        gone(made);
    }
}

static void broken_making(void) {
    static const DWORD some[] = {F_BGR24, F_IDX8};
    static const DWORD ats[] = {QUERIED, SIZED, FORMATTED, RESOLVED, COLORED};
    DWORD i, k, after;
    answer = ODD;
    for (i = 0; i < 2; i++) {
        for (k = 0; k < 5; k++) {
            for (after = 0; after < 3; after++) {
                void *made;
                fail_at = ats[k];
                skipped = after;
                put("fail ");
                number(ats[k]);
                put(" after ");
                number(after);
                put(" ");
                made = made_of(some[i], 1, 7, 10);
                fail_at = NEVER;
                skipped = 0;
                facts(made);
                gone(made);
            }
        }
    }
}

static void refused_making(void) {
    void *made;
    static const struct {
        UINT w, h;
        DWORD mode;
    } asked[] = {{0, 10, 1}, {7, 0, 1}, {0x7fffffff, 0x7fffffff, 1}, {7, 10, 9}, {0, 10, 9}};
    DWORD k;
    for (k = 0; k < sizeof asked / sizeof *asked; k++) {
        put("refused ");
        number(k);
        put(" ");
        made = made_of(F_BGR24, asked[k].mode, asked[k].w, asked[k].h);
        facts(made);
        put(" again ");
        put("made=");
        put_hex((DWORD)CALL4(made, INITIALIZE, &source, 7, 10, 1));
        ended();
        put("  twice made=");
        put_hex((DWORD)CALL4(made, INITIALIZE, &source, 7, 10, 1));
        ended();
        gone(made);
    }
    put("nulls ");
    made = made_of(F_BGR24, 1, 7, 10);
    nulls(made);
    gone(made);
}

void entry(void) {
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    source.table = source_table;
    wic = factory();
    wide = WIDE;
    high = HIGH;
    formats_each();
    broken_making();
    refused_making();
    RELEASE(wic);
    ExitProcess(42);
}
