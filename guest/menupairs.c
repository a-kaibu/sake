/*
 * メニューの行の文字の組の幅を問うゲスト。隣り合う文字の幅が一文字ずつの幅の和と違う組 (字詰め。日本語版 Windows の Yu Gothic UI
 * では "Te" が 1 ピクセル狭い) を、機械の ANSI コードページの文字で探す。体験版 4025deebff58・2199ecb690a9 のメニューの行を並べる
 * のに要る。測り方は guest/menuchars.c と同じ (WM_UAHMEASUREMENUITEM の語 12)。
 *
 * - "ascii": 0x20 から 0x7E の一文字ずつの幅 "文字のバイト:幅"。
 * - "pair.XX" (XX は先の文字のバイト): 0x20 から 0x7E の組のうち、和と違うもの "続く文字のバイト:差"。& は && と書く。
 * - "long.XX" (932 だけ): 先の文字 a と漢字でない全ての文字 b (先頭のバイト 81-84・87 と半角のカタカナと 0x20 から 0x7E) を
 *   "a b a b' ... a" と RUN 個ずつ並べた名前のうち、幅が和と違うものの差の絶対値の合計。その後の "wide.XX" は、違ったときの組 "a b" の差。
 * - "text": 字詰めの組が続く名前と、間に下線の印 & のある名前の、幅と和との差。
 */
#include "menupairs.h"

/* chars[first] と全ての chars[0..limit] の組を計り、和と違うものを書く。 */
static void pairs(const char *name, DWORD first, DWORD limit) {
    HMENU menu = seed();
    DWORD i;
    BOOL any = FALSE;
    for (i = 0; i < limit; i++) {
        *add(add(buffer, chars[first]), chars[i]) = 0;
        AppendMenuA(menu, 0, 100 + i, buffer);
    }
    measure(menu, limit + 1);
    for (i = 0; i < limit; i++) {
        int off = (int)widths[i + 1] - (int)(single[first] + single[i]);
        if (off != 0) {
            if (!any) {
                put(name);
                put_code(chars[first]);
                any = TRUE;
            }
            put(" ");
            put_code(chars[i]);
            put(":");
            put_signed(off);
        }
    }
    if (any) {
        put("\r\n");
    }
}

/* `text` 一つの項目の幅。 */
static DWORD width_of(const char *text) {
    HMENU menu = seed();
    AppendMenuA(menu, 0, 100, text);
    measure(menu, 2);
    return widths[1];
}

static DWORD single_of(unsigned char byte) {
    DWORD i;
    for (i = 0; i < total && chars[i] != byte; i++) {
    }
    return i < total ? single[i] : 0;
}

/* texts の終わりの、タブのある名前の数 (932 だけで計る。1252 のタブの幅は問わない)。 */
#define TABBED 2

static const char *const texts[] = {
    "TeTeTeTeTe", "AVAVAVAVAV", "LTLTLTLTLT", "To. Ty, Yo", "WAVE", "Text", "T&ext", "&Text", "Te&xt", "A&V", "T&&e", "T e", "File", "&File", "Tools", "&Tools", "View", "&View",
    "ff", "fff", "ffff", "fffff", "ffi", "ffl", "fffi", "fi", "fl", "fif", "ff.", "Tff", "f&f", "f&i", "ff&i", "f&fi", "Offline", "Effi&cient", "Pro&file", "T\te", "F\t.",
};

void entry(void) {
    DWORD i;
    DWORD j;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    prepare("menupairs: start\r\n");
    put("ascii");
    for (i = 0; i < ASCII; i++) {
        put(" ");
        put_code(chars[i]);
        put(":");
        put_code((unsigned short)single[i]);
    }
    put("\r\n");
    for (i = 0; i < ASCII; i++) {
        pairs("pair.", i, ASCII);
    }
    for (i = 0; i < sizeof texts / sizeof texts[0] - (GetACP() == 932 ? 0 : TABBED); i++) {
        DWORD width = width_of(texts[i]);
        DWORD sum = 0;
        const char *at;
        for (at = texts[i]; *at != 0; at++) {
            if (*at == '&' && *++at == 0) {
                break;
            }
            sum += single_of((unsigned char)*at);
        }
        put("text ");
        put(texts[i]);
        put(" width=");
        put_hex(width);
        put(" off=");
        put_signed((int)width - (int)sum);
        put("\r\n");
    }
    if (GetACP() == 932) {
        for (j = 0; j < total; j++) {
            if (report("long.", chars[j], runs(chars[j], single[j], chars, single, total))) {
                pairs("wide.", j, total);
            }
        }
    }
    put("menupairs: end\r\n");
    ExitProcess(42);
}
