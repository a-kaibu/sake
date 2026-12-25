/*
 * ゲストの作った源の上の形式の変換器の測定: 初期化の途中と写しの途中の失敗、NULL の出力先、源の大きさが変わるとき。
 */
#include "wicsource.h"
#include "wicconvsource.h"

void entry(void) {
    static const DWORD stages[] = {QUERIED, SIZED, FORMATTED, RESOLVED, COLORED};
    DWORD i, j, k;
    void *made, *palette = NULL;
    HRESULT hr;
    UINT w;
    DWORD dpi[4];
    start();
    CALL1(wic, NEW_PALETTE, &palette);
    for (i = 0; i < 5; i++) {
        for (j = 0; j < 2; j++) {
            for (k = 0; k < 3; k++) {
                /* QueryInterface の成功はポインタを書くことなので、尋ねを断る所は失敗の答えだけ。 */
                if (stages[i] == QUERIED && j == 1) {
                    continue;
                }
                format_at = k == 2 ? F_IDX4 : F_BGR24;
                fail_at = stages[i];
                answer = j == 0 ? ODD : 1;
                refs = 1;
                put("stage ");
                number(i);
                say("");
                put_hex(answer);
                say(k == 0 ? "same" : k == 1 ? "gray" : "idx");
                made = converted(&formats[k == 0 ? F_BGR24 : F_GRAY8].guid, 0, NULL, 0, 0, &hr);
                told("made", hr);
                refed();
                facts(made, palette);
                copied(made, &part, 64, 2048);
                fail_at = NEVER;
                facts(made, palette);
                told("again", CALL7(made, INITIALIZE, &source, &formats[F_GRAY8].guid, 0, 0, 0, 0, 0));
                refed();
                facts(made, palette);
                freed(made);
            }
        }
    }
    /* 二度目の尋ねの失敗。 */
    for (i = 0; i < 2; i++) {
        for (k = 0; k < 2; k++) {
            format_at = F_BGR24;
            fail_at = i == 0 ? SIZED : FORMATTED;
            answer = ODD;
            skipped = 1;
            refs = 1;
            put("second ");
            number(i);
            say(k == 0 ? "same" : "gray");
            made = converted(&formats[k == 0 ? F_BGR24 : F_GRAY8].guid, 0, NULL, 0, 0, &hr);
            told("made", hr);
            refed();
            fail_at = NEVER;
            skipped = 0;
            facts(made, palette);
            told("again", CALL7(made, INITIALIZE, &source, &formats[F_GRAY8].guid, 0, 0, 0, 0, 0));
            refed();
            facts(made, palette);
            freed(made);
        }
    }
    /* 写しの途中の失敗と、失敗でない別の答え。 */
    for (k = 0; k < 4; k++) {
        format_at = F_BGR24;
        refs = 1;
        put("broken");
        number(k);
        made = converted(&formats[k < 2 ? F_BGR24 : F_GRAY8].guid, 0, NULL, 0, 0, &hr);
        ended();
        fail_at = COPIED;
        copies_left = k & 1;
        answer = ODD;
        copied(made, &part, 64, 2048);
        answer = 1;
        wrote = 1;
        copies_left = k & 1;
        copied(made, &part, 64, 2048);
        wrote = 0;
        fail_at = NEVER;
        freed(made);
    }
    /* 写しのときに源の大きさが変わる。 */
    for (k = 0; k < 2; k++) {
        format_at = F_BGR24;
        refs = 1;
        put("shrunk");
        number(k);
        made = converted(&formats[k == 0 ? F_BGR24 : F_GRAY8].guid, 0, NULL, 0, 0, &hr);
        ended();
        wide = 9;
        high = 11;
        copies(made);
        facts(made, NULL);
        wide = 13;
        high = 19;
        freed(made);
    }
    /* NULL の出力先。 */
    for (k = 0; k < 2; k++) {
        format_at = F_BGR24;
        refs = 1;
        put(k == 0 ? "nulls gray" : "nulls same");
        made = converted(&formats[k == 0 ? F_GRAY8 : F_BGR24].guid, 0, NULL, 0, 0, &hr);
        ended();
        put(" ");
        told("size null", CALL2(made, GET_SIZE, NULL, &w));
        told("format null", CALL1(made, GET_FORMAT, NULL));
        ended();
        put(" ");
        told("resolution null", CALL2(made, GET_RESOLUTION, NULL, dpi));
        ended();
        put(" ");
        told("palette null", CALL1(made, COPY_PALETTE, NULL));
        ended();
        freed(made);
    }
    /* NULL の源と、二度の初期化。 */
    format_at = F_BGR24;
    refs = 1;
    CALL1(wic, NEW_CONVERTER, &made);
    put("null");
    told("made", CALL7(made, INITIALIZE, NULL, &formats[F_GRAY8].guid, 0, 0, 0, 0, 0));
    ended();
    freed(made);
    refs = 1;
    put("twice");
    made = converted(&formats[F_GRAY8].guid, 0, NULL, 0, 0, &hr);
    told("made", hr);
    refed();
    told("again", CALL7(made, INITIALIZE, &source, &formats[F_GRAY8].guid, 0, 0, 0, 0, 0));
    refed();
    freed(made);
    RELEASE(palette);
    RELEASE(wic);
    ExitProcess(42);
}
