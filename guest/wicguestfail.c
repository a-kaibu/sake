/*
 * ゲストの作った源 (IWICBitmapSource) の上の切り抜きと向きの変換の測定: 引数の拒み、パレット、初期化と写しの途中の失敗、
 * 写しのときに源の大きさが変わるとき。
 */
#include "wicsource.h"

static void asked(void *made, void *palette) {
    UINT w = 0, h = 0;
    DWORD dpi[4] = {0, 0, 0, 0};
    GUID got;
    fill(&got, 0, sizeof got);
    put(" ");
    told("size", CALL2(made, GET_SIZE, &w, &h));
    say("");
    number(w);
    put("x");
    number(h);
    told("format", CALL1(made, GET_FORMAT, &got));
    say("");
    put_hex(got.data1);
    put_hex(got.data4[7]);
    told("resolution", CALL2(made, GET_RESOLUTION, &dpi[0], &dpi[2]));
    say("");
    put_hex(dpi[1]);
    put_hex(dpi[3]);
    told("palette", CALL1(made, COPY_PALETTE, palette));
    ended();
}

static void refused(void *made) {
    UINT w = 0;
    DWORD dpi[2];
    put(" ");
    told("size null", CALL2(made, GET_SIZE, NULL, &w));
    told("size null", CALL2(made, GET_SIZE, &w, NULL));
    told("format null", CALL1(made, GET_FORMAT, NULL));
    told("resolution null", CALL2(made, GET_RESOLUTION, NULL, dpi));
    told("resolution null", CALL2(made, GET_RESOLUTION, dpi, NULL));
    told("palette null", CALL1(made, COPY_PALETTE, NULL));
    ended();
}

void entry(void) {
    static const WICRECT rects[] = {{0, 0, 2, 3}, {3, 5, 9, 2}, {-1, 0, 2, 2}, {0, 0, 0, 2}, {0, 0, 2, 0}, {0, 0, 2, -2}, {12, 18, 2, 2}, {100, 100, 2, 2}, {0, 0, 0x7fffffff, 1}};
    static const WICRECT part = {1, 2, 11, 16};
    static const DWORD stages[] = {QUERIED, SIZED, FORMATTED};
    static const DWORD answers[] = {ODD, 1};
    DWORD i, j, k;
    void *made, *palette = NULL;
    HRESULT hr;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    source.table = source_table;
    wic = factory();
    wide = 13;
    high = 19;
    /* 引数の拒みと、大きさと行の幅の確かめ。 */
    format_at = F_GRAY8;
    for (j = 0; j < 5; j++) {
        refs = 1;
        if (j < 4) {
            put("args");
            say(option_names[j == 3 ? 4 : j]);
            made = turned(options[j == 3 ? 4 : j], &hr);
        } else {
            put("args clip");
            made = clipped(&part, &hr);
        }
        ended();
        for (k = 0; k < sizeof rects / sizeof *rects; k++) {
            copied(made, &rects[k], 100, 1024);
        }
        copied(made, &rects[0], 1, 1024);
        copied(made, &rects[0], 0, 1024);
        copied(made, &rects[0], 100, 201);
        copied(made, &rects[0], 100, 202);
        copied(made, &rects[0], 0x7fffffff, 0xffffffffu);
        put(" ");
        told("null out", CALL4(made, COPY_PIXELS, &rects[0], 100, 1024, NULL));
        ended();
        refused(made);
        copied(made, &rects[0], 100, 1024);
        freed(made);
    }
    /* パレット。 */
    format_at = F_IDX4;
    CALL1(wic, NEW_PALETTE, &palette);
    for (j = 0; j < 3; j++) {
        UINT count = 0;
        refs = 1;
        put(j == 2 ? "palette clip" : "palette turn");
        made = j == 2 ? clipped(&part, &hr) : turned(j, &hr);
        ended();
        asked(made, palette);
        CALL1(palette, PALETTE_COUNT, &count);
        put(" colors ");
        number(count);
        ended();
        fail_at = RESOLVED;
        answer = ODD;
        asked(made, palette);
        fail_at = COLORED;
        asked(made, palette);
        answer = 1;
        asked(made, palette);
        fail_at = NEVER;
        put(" again");
        told("made", CALL2(made, INITIALIZE, &source, j == 2 ? (DWORD)&part : 0));
        refed();
        freed(made);
    }
    RELEASE(palette);
    /* 初期化の途中の失敗。 */
    format_at = F_GRAY8;
    for (i = 0; i < 3; i++) {
        /* QueryInterface の成功はポインタを書くことなので、尋ねを断る所は失敗の答えだけ。 */
        for (j = 0; j < (stages[i] == QUERIED ? 1u : 2u); j++) {
            fail_at = stages[i];
            answer = answers[j];
            for (k = 0; k < 3; k++) {
                refs = 1;
                put("stage ");
                number(i);
                say("");
                put_hex(answer);
                made = k == 2 ? clipped(&part, &hr) : turned(k, &hr);
                told("made", hr);
                refed();
                fail_at = NEVER;
                asked(made, NULL);
                copied(made, &rects[0], 100, 1024);
                freed(made);
                fail_at = stages[i];
            }
        }
    }
    fail_at = NEVER;
    /* 写しの途中の失敗。0 は大きさを聞く所。 */
    for (j = 0; j < 5; j++) {
        static const DWORD tried[] = {0, 1, 2, 4, 1};
        for (k = 0; k < 4; k++) {
            refs = 1;
            put("broken");
            say(option_names[tried[j]]);
            say("");
            number(k);
            made = turned(options[tried[j]], &hr);
            ended();
            fail_at = k == 3 ? SIZED : COPIED;
            copies_left = k;
            answer = k == 2 ? 1 : ODD;
            copied(made, j == 4 ? &part : NULL, 128, 4096);
            fail_at = NEVER;
            freed(made);
        }
    }
    /* 写しのときに源の大きさが変わる。 */
    for (j = 1; j < 5; j++) {
        refs = 1;
        put("shrunk");
        say(option_names[j]);
        made = turned(options[j], &hr);
        ended();
        wide = 9;
        high = 11;
        copied(made, &rects[0], 100, 1024);
        copied(made, NULL, 100, 2048);
        asked(made, NULL);
        wide = 13;
        high = 19;
        freed(made);
    }
    RELEASE(wic);
    ExitProcess(42);
}
