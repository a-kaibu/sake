/*
 * ゲストの作った源の上の形式の変換器の測定: 引数の拒みとディザ。
 */
#include "wicsource.h"
#include "wicconvsource.h"

void entry(void) {
    static GUID strange = {0x12345678, 0, 0, {0, 0, 0, 0, 0, 0, 0, 1}};
    DWORD i, j;
    void *made, *given = NULL, *fixed = NULL, *blank = NULL;
    HRESULT hr;
    start();
    CALL1(wic, NEW_PALETTE, &given);
    CALL2(given, PALETTE_PREDEFINED, 3, 0);
    CALL1(wic, NEW_PALETTE, &fixed);
    CALL2(fixed, PALETTE_PREDEFINED, 2, 0);
    CALL1(wic, NEW_PALETTE, &blank);
    /* 引数の拒み。 */
    for (i = 0; i < 3; i++) {
        static const DWORD srcs[] = {F_BGR24, F_IDX4, F_GRAY8};
        format_at = srcs[i];
        for (j = 0; j < 8; j++) {
            const GUID *target = &formats[F_BW].guid;
            DWORD dither = 0, kind = 0, high_word = 0;
            void *with = NULL;
            /* 灰色の源を索引の形式へパレット無しで変えると、Windows は落ちる。 */
            if (j == 4 && i == 2) {
                continue;
            }
            refs = 1;
            put("refuse");
            number(i);
            say("");
            number(j);
            if (j == 0) target = &strange;
            if (j == 1) dither = 99;
            if (j == 2) kind = 99;
            if (j == 3) high_word = 0x40690000;
            if (j == 4) target = &formats[F_IDX8].guid;
            if (j == 5) { target = &formats[F_IDX8].guid; kind = 3; dither = 99; }
            if (j == 6) { target = &formats[F_IDX8].guid; with = blank; }
            if (j == 7) { target = &formats[srcs[i]].guid; dither = 99; high_word = 0x40690000; }
            made = converted(target, dither, with, high_word, kind, &hr);
            told("made", hr);
            refed();
            copied(made, &part, 64, 2048);
            told("again", CALL7(made, INITIALIZE, &source, &formats[F_GRAY8].guid, 0, 0, 0, 0, 0));
            refed();
            freed(made);
        }
    }
    /* ディザ。誤差を散らすものは、続きでない行なら始めの行からたどる。 */
    for (i = 0; i < 4; i++) {
        format_at = F_BGR24;
        refs = 1;
        put("dither");
        number(i);
        made = i < 2 ? converted(&formats[F_BW].guid, 8, i & 1 ? fixed : NULL, 0, i & 1 ? 0 : 2, &hr) : converted(&formats[F_IDX8].guid, 8, i & 1 ? given : NULL, 0, i & 1 ? 0 : 2, &hr);
        told("made", hr);
        refed();
        copies(made);
        copied(made, &next, 64, 2048);
        copied(made, &low, 64, 2048);
        freed(made);
    }
    RELEASE(given);
    RELEASE(fixed);
    RELEASE(blank);
    RELEASE(wic);
    ExitProcess(42);
}
