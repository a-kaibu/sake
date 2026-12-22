/*
 * DirectWrite の文字のレイアウトの両端揃え (JUSTIFIED) で、文字ごとの広がり方の組。書体は MS ゴシックから選ばせる。
 *
 * - group: 「一」に挟んで行を 14 (大きさ 16) 広げたときの、前の「一」の広がり・その文字のずらしと広がり・後の「一」のずらしが同じ文字の範囲。
 * - squeeze: 折り返さずに縮めたときの、その文字の縮み。
 * - joined: 前の「一」とまとまる文字。 other: 一行目が三つのまとまりにならない文字。
 *
 * 同じ実行ファイルを Windows 実機と sake で動かし、標準出力と終了コードを比べる。
 */
#include "dwrender.h"

#define PLANES 0x40000u
#define END (PLANES + 0x200u)
#define ROOM 256

/* 並びの `k` 番目の文字。面 0 から 3 の後に、面 14 の初めの 0x200 が続く。 */
static DWORD point_of(DWORD k) { return k < PLANES ? k : k - PLANES + 0xE0000u; }

typedef struct {
    DWORD words[4];
} Signs;
static Signs groups[255];
static unsigned char group_of[END];
static DWORD group_count;
static WCHAR line_text[32];
static DWORD text_length, line_end;
static void *format;

/* 一行目の字ごとの送り幅とずらし。 */
static DWORD advances[ROOM], offsets[ROOM], starts[ROOM];

static HRESULT WINAPI kept_run(void *self, void *context, DWORD x, DWORD y, DWORD measuring, const GlyphRun *run, const RunDescription *about, void *effect) {
    DWORD i, k;
    (void)self;
    (void)context;
    (void)x;
    (void)y;
    (void)measuring;
    (void)effect;
    for (i = 0; i < about->length; i++) {
        DWORD at = about->position + i;
        DWORD last = run->count, next;
        float sum = 0;
        if (at >= ROOM || (i > 0 && about->clusters[i] == about->clusters[i - 1])) {
            continue;
        }
        for (next = i + 1; next < about->length; next++) {
            if (about->clusters[next] != about->clusters[i]) {
                last = about->clusters[next];
                break;
            }
        }
        for (k = about->clusters[i]; k < last; k++) {
            sum += *(const float *)&run->advances[k];
        }
        advances[at] = *(DWORD *)&sum;
        offsets[at] = run->count > about->clusters[i] && run->offsets != NULL ? run->offsets[2 * about->clusters[i]] : 0;
        starts[at] = 1;
    }
    return 0;
}
static HRESULT WINAPI kept_query(void *self, const GUID *iid, void **got) {
    (void)self;
    (void)iid;
    *got = NULL;
    return (HRESULT)0x80004002u;
}
static DWORD WINAPI kept_ref(void *self) {
    (void)self;
    return 1;
}
static HRESULT WINAPI kept_snapping(void *self, void *context, BOOL *disabled) {
    (void)self;
    (void)context;
    *disabled = 1;
    return 0;
}
static HRESULT WINAPI kept_transform(void *self, void *context, DWORD *matrix) {
    DWORD i;
    (void)self;
    (void)context;
    for (i = 0; i < 6; i++) {
        matrix[i] = i == 0 || i == 3 ? F_ONE : 0;
    }
    return 0;
}
static HRESULT WINAPI kept_pixels(void *self, void *context, DWORD *pixels) {
    (void)self;
    (void)context;
    *pixels = F_ONE;
    return 0;
}
static const void *const KEPT[] = {(const void *)kept_query, (const void *)kept_ref, (const void *)kept_ref, (const void *)kept_snapping, (const void *)kept_transform, (const void *)kept_pixels, (const void *)kept_run, (const void *)on_underline, (const void *)on_strike, (const void *)on_inline};
static const void *const *keeper = KEPT;

static float real(DWORD bits) { return *(float *)&bits; }
static DWORD bits(float value) { return *(DWORD *)&value; }

/* `character` を挟んだ文字列。後ろに折り返しを起こす長い語を続ける。 */
static void write_text(DWORD character) {
    DWORD i;
    text_length = 0;
    line_text[text_length++] = 0x4E00;
    if (character < 0x10000u) {
        line_text[text_length++] = (WCHAR)character;
    } else {
        line_text[text_length++] = (WCHAR)(0xD800u + ((character - 0x10000u) >> 10));
        line_text[text_length++] = (WCHAR)(0xDC00u + (character & 0x3FFu));
    }
    line_text[text_length++] = 0x4E00;
    line_end = text_length;
    line_text[text_length++] = ' ';
    for (i = 0; i < 16; i++) {
        line_text[text_length++] = 'a';
    }
}
static BOOL alike(const Signs *a, const Signs *b) {
    DWORD i;
    for (i = 0; i < COUNT(a->words) && a->words[i] == b->words[i]; i++) {
    }
    return i == COUNT(a->words);
}
/* 広がりを 1/64 に丸めた値。幅の違う文字を同じ組にする。 */
static DWORD rounded(float value) { return (DWORD)(int)(value * 64 + (value < 0 ? -0.5f : 0.5f)); }

static void measured(DWORD character, DWORD wrapping, float slack, Signs *signs) {
    static DWORD found[64][2];
    DWORD count = 0, i;
    void *layout = NULL;
    float whole, natural;
    signs->words[0] = signs->words[1] = signs->words[2] = signs->words[3] = MARK;
    SLOT(factory, 18, LAYOUTFN)(factory, line_text, text_length, format, 0x49742400u, 0x42c80000u, &layout);
    SLOT(layout, 62, ITEMSFN)(layout, found, COUNT(found), &count);
    if ((found[0][1] & 0xFFFFu) != 1) {
        signs->words[0] = 0x10000u;
        release(layout);
        return;
    }
    if ((found[1][1] & 0xFFFFu) != line_end - 2 || (found[2][1] & 0xFFFFu) != 1) {
        signs->words[0] = 0x20000u;
        release(layout);
        return;
    }
    whole = real(found[0][0]) + real(found[1][0]) + real(found[2][0]);
    if (wrapping != 0) {
        whole = 0;
        for (i = 0; i < count; i++) {
            whole += real(found[i][0]);
        }
    }
    SLOT(layout, 58, DRAWFN)(layout, NULL, (void *)&keeper, 0, 0);
    natural = real(offsets[1]);
    SLOT(layout, 28, SETFN)(layout, bits(whole + slack));
    SLOT(layout, 3, SETFN)(layout, 3);
    SLOT(layout, 5, SETFN)(layout, wrapping);
    for (i = 0; i < COUNT(starts); i++) {
        starts[i] = 0;
    }
    SLOT(layout, 58, DRAWFN)(layout, NULL, (void *)&keeper, 0, 0);
    if (!starts[0] || !starts[1] || !starts[line_end - 1]) {
        signs->words[0] = 0x30000u;
    } else {
        signs->words[0] = rounded(real(advances[0]) - real(found[0][0]));
        signs->words[1] = rounded(real(offsets[1]) - natural);
        signs->words[2] = rounded(real(advances[1]) - real(found[1][0]));
        signs->words[3] = rounded(real(offsets[line_end - 1]));
    }
    release(layout);
    (void)character;
}
static void ranges(DWORD group) {
    DWORD first = END, on_line = 0, k;
    for (k = 0; k <= END; k++) {
        BOOL now = k < END && group_of[k] == group;
        if (now && first == END) {
            first = k;
        } else if (!now && first != END) {
            add(on_line == 0 ? " " : ",");
            add_hex(point_of(first), 5);
            if (first != k - 1) {
                add("-");
                add_hex(point_of(k - 1), 5);
            }
            first = END;
            if (++on_line == 16) {
                flush();
                on_line = 0;
            }
        }
    }
    if (on_line != 0) {
        flush();
    }
}
static void swept(const char *name, DWORD wrapping, float slack) {
    DWORD k, i;
    group_count = 0;
    for (k = 0; k < END; k++) {
        Signs signs;
        write_text(point_of(k));
        measured(k, wrapping, slack, &signs);
        for (i = 0; i < group_count && !alike(&groups[i], &signs); i++) {
        }
        if (i == group_count && i < COUNT(groups) - 1) {
            groups[group_count++] = signs;
        }
        group_of[k] = (unsigned char)i;
    }
    for (i = 0; i < group_count; i++) {
        add(name);
        add(" ");
        add_words(groups[i].words, COUNT(groups[i].words));
        flush();
        ranges(i);
    }
}
void entry(void) {
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    begin_fonts("dwjustset");
    format = gothic(0x41800000u);
    swept("group", 0, 14.0f);
    swept("squeeze", 1, -200.0f);
    put("dwjustset: done\r\n");
    ExitProcess(42);
}
