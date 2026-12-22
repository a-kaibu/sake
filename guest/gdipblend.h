/* グラデーションの筆の混ぜ方 (Blend・PresetBlend・LinearBlend・SigmaBlend) の書き出しと格子。
 *
 * 線と道のグラデーションが同じ格子を通る。呼ぶ関数は、この前に GET_COUNT・GET_BLEND・SET_BLEND・GET_PRESET_COUNT・GET_PRESET・
 * SET_PRESET・SET_LINEAR・SET_SIGMA として決める。 */
#ifndef GDIPBLEND_H
#define GDIPBLEND_H

#include "gdiplus.h"

#define NOT_A_NUMBER 0x7fc00000u
#define INFINITY_BITS 0x7f800000u
#define MOST 520u

static REAL factors[MOST];
static REAL places[MOST];

static void clear(void) {
    DWORD i;
    for (i = 0; i < MOST; i++) {
        factors[i] = UNSET;
        places[i] = UNSET;
    }
}

/* 混ぜ方: 数と、書けるだけの係数と位置。色の並びを持つ筆の係数を GET_BLEND で読むと Windows は落ちるので、読まない。 */
static void say_blends(GPOBJ brush) {
    int count = 0;
    int colors = 0;
    DWORD status;
    GET_PRESET_COUNT(brush, &colors);
    count = (int)UNSET;
    status = GET_COUNT(brush, &count);
    say(" b");
    say_dec(status);
    say(":");
    say_hex((DWORD)count);
    if (status == 0 && colors <= 0 && count > 0 && count <= (int)MOST) {
        clear();
        say(" ");
        say_dec(GET_BLEND(brush, factors, places, count));
        say_words(factors, (DWORD)count);
        say(" /");
        say_words(places, (DWORD)count);
    }
    count = (int)UNSET;
    status = GET_PRESET_COUNT(brush, &count);
    say(" c");
    say_dec(status);
    say(":");
    say_hex((DWORD)count);
    if (status == 0 && count > 0 && count <= (int)MOST) {
        clear();
        say(" ");
        say_dec(GET_PRESET(brush, factors, places, count));
        say_words(factors, (DWORD)count);
        say(" /");
        say_words(places, (DWORD)count);
    }
}

/* 混ぜ方を置いて読み返す。 */
static inline void blend(GPOBJ brush, const REAL *factor, const REAL *place, int count) {
    say("blend ");
    say_hex((DWORD)count);
    say(" ");
    say_status(SET_BLEND(brush, factor, place, count));
    say(" =");
    say_blends(brush);
    end_line();
}

static inline void preset(GPOBJ brush, const DWORD *color, const REAL *place, int count) {
    say("preset ");
    say_hex((DWORD)count);
    say(" ");
    say_status(SET_PRESET(brush, color, place, count));
    say(" =");
    say_blends(brush);
    end_line();
}

/* 溜めの長さごとの読み出し。色の並びは、Windows が確保したままの内容を写す所を書かない: 並びを持たない筆の色と、並びの外。
 * 道のグラデーション (PRESET_AT_END が 1) は、溜めが並びより長ければ初めに、断るときも色に、確保したままの内容を写す。 */
static inline void lengths(const char *name, GPOBJ brush, int held) {
    int count;
    int i;
    for (count = -1; count < 6; count++) {
        int first = PRESET_AT_END && count > held ? count - held : 0;
        DWORD status;
        clear();
        say(name);
        say(" ");
        say_hex((DWORD)count);
        say("=");
        if (held == 0) {
            say_status(GET_BLEND(brush, factors, places, count));
            say_words(factors, 5);
            say(" /");
            say_words(places, 5);
            clear();
        }
        say(" ");
        status = GET_PRESET(brush, factors, places, count);
        say_status(status);
        for (i = 0; i < 5; i++) {
            BOOL copied = i >= first && i < first + held;
            say(" ");
            if (i >= count || (status == 0 ? copied : held != 0 && !PRESET_AT_END)) {
                say_hex(factors[i]);
            }
        }
        say(" /");
        for (i = 0; i < 5; i++) {
            say(" ");
            if (i >= count || status != 0 || (i >= first && i < first + held)) {
                say_hex(places[i]);
            }
        }
        end_line();
    }
}

static inline void blends(GPOBJ brush) {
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
    for (i = 0; i < 14; i++) {
        blend(brush, &SPOTS[i], PLACES[0], 1);
    }
    SET_BLEND(brush, FACTORS, PLACES[0], 4);
    lengths("get.blend", brush, 0);
    SET_PRESET(brush, COLORS, PLACES[0], 4);
    lengths("get.preset", brush, 4);
    for (count = -1; count < 4; count++) {              /* 色の並びより短い溜めなら、係数を読む前に断る */
        clear();
        say("get.short ");
        say_hex((DWORD)count);
        say("=");
        say_status(GET_BLEND(brush, factors, places, count));
        say_words(factors, 4);
        say(" /");
        say_words(places, 4);
        end_line();
    }
    SET_BLEND(brush, FACTORS, PLACES[0], 1);
    lengths("get.one", brush, 0);
    for (i = 0; i < 14; i++) {
        for (j = 0; j < 14; j++) {
            if (i < 2 || j < 2 || i == j) {
                say("linear ");
                say_hex(SPOTS[i]);
                say(" ");
                say_hex(SPOTS[j]);
                say("=");
                SET_PRESET(brush, COLORS, PLACES[0], 4);
                say_status(SET_LINEAR(brush, SPOTS[i], SPOTS[j]));
                say_blends(brush);
                end_line();
            }
        }
    }
}

/* 釣鐘の混ぜ方。長いので、値は選んだ中心と高さだけ。 */
static inline void sigmas(GPOBJ brush) {
    static const REAL SPOTS[14] = {0, ONE, 0x3f000000, 0x3e99999a, 0x3f7fffff, 0x34000000, 0x33ffffff, 0x80000000, 0xb3800000, 0xbf000000, 0x3f800001, 0x40000000, NOT_A_NUMBER, 0x3dcccccd};
    static const DWORD COLORS[2] = {0x11223344, 0xff00ff00};
    static const REAL ENDS[2] = {0, ONE};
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
            SET_PRESET(brush, COLORS, ENDS, 2);
            say_status(SET_SIGMA(brush, SPOTS[i], SPOTS[j]));
            GET_COUNT(brush, &count);
            say_words((const DWORD *)&count, 1);
            GET_PRESET_COUNT(brush, &count);
            say_words((const DWORD *)&count, 1);
            end_line();
        }
        if (i < 7 || i == 13) {
            SET_SIGMA(brush, SPOTS[i], i == 3 ? 0x3f333333 : ONE);
            say("sigma.set=");
            say_blends(brush);
            end_line();
        }
    }
}

#endif
