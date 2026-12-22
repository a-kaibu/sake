/*
 * GDI+ の線のグラデーションの筆の混ぜ方 (Blend・PresetBlend・LinearBlend・SigmaBlend) の格子。
 *
 * 並びの長さ・端の位置・読み出しの溜めの長さ・頂の場所と高さを変えて、置いた答えと読み返した並びを書く。
 */
#include "gdipline.h"

/* 混ぜ方を置いて読み返す。 */
static void blend(GPOBJ brush, const REAL *factor, const REAL *place, int count) {
    say("blend ");
    say_hex((DWORD)count);
    say(" ");
    say_status(GdipSetLineBlend(brush, factor, place, count));
    say(" =");
    say_blends(brush);
    end_line();
}

static void preset(GPOBJ brush, const DWORD *color, const REAL *place, int count) {
    say("preset ");
    say_hex((DWORD)count);
    say(" ");
    say_status(GdipSetLinePresetBlend(brush, color, place, count));
    say(" =");
    say_blends(brush);
    end_line();
}

/* 溜めの長さごとの読み出し。色の並びは、Windows が確保したままの内容を写す所を書かない: 並びを持たない筆の色と、並びより後。 */
static void lengths(const char *name, GPOBJ brush, int held) {
    int count;
    int i;
    for (count = -1; count < 6; count++) {
        DWORD status;
        clear();
        say(name);
        say(" ");
        say_hex((DWORD)count);
        say("=");
        if (held == 0) {
            say_status(GdipGetLineBlend(brush, factors, places, count));
            say_words(factors, 5);
            say(" /");
            say_words(places, 5);
            clear();
        }
        say(" ");
        status = GdipGetLinePresetBlend(brush, factors, places, count);
        say_status(status);
        for (i = 0; i < 5; i++) {
            BOOL written = status == 0 || held == 0;
            say(" ");
            if (i >= count || !written || i < held) {
                say_hex(factors[i]);
            }
        }
        say(" /");
        for (i = 0; i < 5; i++) {
            say(" ");
            if (i >= count || status != 0 || i < held) {
                say_hex(places[i]);
            }
        }
        end_line();
    }
}

static void blends(void) {
    static const REAL FACTORS[4] = {0x3f000000, NOT_A_NUMBER, 0xbf800000, 0x40000000};
    static const DWORD COLORS[4] = {0x11223344, 0xff00ff00, 0, 0xffffffff};
    static const REAL PLACES[26][4] = {
        {0, 0x3e800000, 0x3f000000, ONE},
        {0, ONE, ONE, ONE},
        {0x80000000, 0x3f000000, 0x3f000000, ONE},
        {0, 0x3f000000, 0x3e800000, ONE},                /* 減る */
        {0, 0x40000000, 0xbf800000, ONE},                /* 範囲の外 */
        {0, NOT_A_NUMBER, 0x3f000000, ONE},
        {0x00000001, 0x3f000000, 0x3f000000, ONE},
        {0x33ffffff, 0x3f000000, 0x3f000000, ONE},
        {0x34000000, 0x3f000000, 0x3f000000, ONE},
        {0, 0x3f000000, 0x3f000000, 0x3f7fffff},
        {0, 0x3f000000, 0x3f000000, 0x3f7ffffe},
        {0, 0x3f000000, 0x3f000000, 0x3f800001},
        {NOT_A_NUMBER, 0x3f000000, 0x3f000000, ONE},
        {0, 0x3f000000, 0x3f000000, NOT_A_NUMBER},
        {0x34000001, 0x3f000000, 0x3f000000, ONE},
        {0x35000000, 0x3f000000, 0x3f000000, ONE},
        {0x358637bd, 0x3f000000, 0x3f000000, ONE},
        {0x3dcccccd, 0x3f000000, 0x3f000000, ONE},
        {0xb4000001, 0x3f000000, 0x3f000000, ONE},
        {0xbf000000, 0x3f000000, 0x3f000000, ONE},
        {0, 0x3f000000, 0x3f000000, 0x3f7ffffd},
        {0, 0x3f000000, 0x3f000000, 0x3f7ffff0},
        {0, 0x3f000000, 0x3f000000, 0x3f700000},
        {0, 0x3f000000, 0x3f000000, 0x3f800002},
        {0, 0x3f000000, 0x3f000000, 0x40000000},
        {0, 0x3f000000, 0x3f000000, 0},
    };
    static const REAL SPOTS[14] = {0, ONE, 0x3f000000, 0x3e99999a, 0x3f7fffff, 0x34000000, 0x33ffffff, 0x80000000, 0xb3800000, 0xbf000000, 0x3f800001, 0x40000000, NOT_A_NUMBER, 0x3f7ffffd};
    GPOBJ brush = plain();
    DWORD i;
    DWORD j;
    int count;
    lengths("get.none", brush, 0);
    for (count = -1; count < 5; count++) {
        blend(brush, FACTORS, PLACES[0], count);
        preset(brush, COLORS, PLACES[0], count);
        blend(brush, FACTORS, PLACES[1], count);
        preset(brush, COLORS, PLACES[1], count);
    }
    for (i = 0; i < 26; i++) {
        blend(brush, FACTORS, PLACES[i], 4);
        preset(brush, COLORS, PLACES[i], 4);
        blend(brush, FACTORS, PLACES[i], 1);
        preset(brush, COLORS, PLACES[i], 1);
    }
    GdipSetLineBlend(brush, FACTORS, PLACES[0], 4);
    lengths("get.blend", brush, 0);
    GdipSetLinePresetBlend(brush, COLORS, PLACES[0], 4);
    lengths("get.preset", brush, 4);
    GdipSetLineBlend(brush, FACTORS, PLACES[0], 1);
    lengths("get.one", brush, 0);
    for (i = 0; i < 14; i++) {
        for (j = 0; j < 14; j++) {
            if (i < 2 || j < 2 || i == j) {
                say("linear ");
                say_hex(SPOTS[i]);
                say(" ");
                say_hex(SPOTS[j]);
                say("=");
                GdipSetLinePresetBlend(brush, COLORS, PLACES[0], 4);
                say_status(GdipSetLineLinearBlend(brush, SPOTS[i], SPOTS[j]));
                say_blends(brush);
                end_line();
            }
        }
    }
    GdipDeleteBrush(brush);
}

/* 釣鐘の混ぜ方。長いので、値は選んだ中心と高さだけ。 */
static void sigmas(void) {
    static const REAL SPOTS[14] = {0, ONE, 0x3f000000, 0x3e99999a, 0x3f7fffff, 0x34000000, 0x33ffffff, 0x80000000, 0xb3800000, 0xbf000000, 0x3f800001, 0x40000000, NOT_A_NUMBER, 0x3dcccccd};
    static const DWORD COLORS[2] = {0x11223344, 0xff00ff00};
    static const REAL ENDS[2] = {0, ONE};
    GPOBJ brush = plain();
    DWORD i;
    DWORD j;
    for (i = 0; i < 14; i++) {
        for (j = 0; j < 14; j++) {
            int count = (int)UNSET;
            say("sigma ");
            say_hex(SPOTS[i]);
            say(" ");
            say_hex(SPOTS[j]);
            say("=");
            GdipSetLinePresetBlend(brush, COLORS, ENDS, 2);
            say_status(GdipSetLineSigmaBlend(brush, SPOTS[i], SPOTS[j]));
            GdipGetLineBlendCount(brush, &count);
            say_words((const DWORD *)&count, 1);
            GdipGetLinePresetBlendCount(brush, &count);
            say_words((const DWORD *)&count, 1);
            end_line();
        }
        if (i < 7 || i == 13) {
            GdipSetLineSigmaBlend(brush, SPOTS[i], i == 3 ? 0x3f333333 : ONE);
            say("sigma.set=");
            say_blends(brush);
            end_line();
        }
    }
    GdipDeleteBrush(brush);
}

void entry(void) {
    DWORD token;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    say("gdipblend: start\r\n");
    SetLastError(MARK);
    token = gp_start();
    blends();
    sigmas();
    GdiplusShutdown(token);
    say("gdipblend: end\r\n");
    gp_flush();
    ExitProcess(42);
}
