/*
 * DPI を指定する GetSystemMetricsForDpi・AdjustWindowRectExForDpi・SystemParametersInfoForDpi。CI の Windows の画面は 96 dpi で、
 * 指定する DPI (96・120・144・192 と 0) ごとの値を書く。
 */
#include "out.h"
#include "user.h"
#include "dpiimports.h"

#define MARK 1234u

typedef unsigned char BYTE;

typedef struct {
    LONG height, width, escapement, orientation, weight;
    BYTE italic, underline, strikeout, charset, out_precision, clip_precision, quality, pitch;
    unsigned short face[32];
} LOGFONTW_;

typedef struct {
    UINT size;
    int border, scroll_width, scroll_height, caption_width, caption_height;
    LOGFONTW_ caption;
    int small_width, small_height;
    LOGFONTW_ small;
    int menu_width, menu_height;
    LOGFONTW_ menu, status, message;
    int padded;
} METRICS_;

typedef struct {
    UINT size;
    int horizontal, vertical, wrap;
    LOGFONTW_ font;
} ICONS_;

static const UINT dpis[6] = {96, 120, 144, 192, 50, 0};

static void number(int value) {
    put(" ");
    put_hex((DWORD)value);
}

static void metrics(void) {
    int index, i;
    for (index = 0; index <= 100; index++) {
        /* 93 の値は実行ごとに変わる (guest/metrics.c も呼ばない)。 */
        if (index == 93) {
            continue;
        }
        line("metric", (DWORD)index);
        for (i = 0; i < 6; i++) {
            SetLastError(MARK);
            number(GetSystemMetricsForDpi(index, dpis[i]));
            number((int)GetLastError());
        }
        put("\r\n");
    }
}

static void rects(void) {
    static const DWORD styles[6] = {0x00CF0000u, 0x80800000u, 0x00C80000u, 0x00040000u, 0x40000000u, 0x80400000u};
    static const DWORD ex[4] = {0, 0x80u, 0x200u, 0x201u};
    int s, e, i, menu;
    for (s = 0; s < 6; s++) {
        for (e = 0; e < 4; e++) {
            for (menu = 0; menu < 2; menu++) {
                put("rect");
                number((int)styles[s]);
                number((int)ex[e]);
                number(menu);
                put("\r\n");
                for (i = 0; i < 6; i++) {
                    RECT rect = {100, 100, 300, 200};
                    SetLastError(MARK);
                    number(AdjustWindowRectExForDpi(&rect, styles[s], menu, ex[e], dpis[i]));
                    number(rect.left);
                    number(rect.top);
                    number(rect.right);
                    number(rect.bottom);
                    number((int)GetLastError());
                    put("\r\n");
                }
            }
        }
    }
}

static void wide(const unsigned short *text) {
    char narrow[33];
    int i;
    for (i = 0; i < 32 && text[i] != 0; i++) {
        narrow[i] = text[i] < 0x80 ? (char)text[i] : '?';
    }
    narrow[i] = 0;
    put(narrow);
}

static void font(const char *name, const LOGFONTW_ *f) {
    put(name);
    number(f->height);
    number(f->width);
    number(f->weight);
    number(f->charset);
    number(f->quality);
    number(f->pitch);
    put(" ");
    wide(f->face);
    put("\r\n");
}

static void parameters(void) {
    int i;
    for (i = 0; i < 6; i++) {
        METRICS_ m;
        ICONS_ icons;
        LOGFONTW_ title;
        BYTE *bytes = (BYTE *)&m;
        unsigned at;
        for (at = 0; at < sizeof(m); at++) {
            bytes[at] = 0;
        }
        m.size = sizeof(m);
        line("dpi", dpis[i]);
        SetLastError(MARK);
        number(SystemParametersInfoForDpi(0x29, sizeof(m), &m, 0, dpis[i]));
        number((int)GetLastError());
        number(m.border);
        number(m.scroll_width);
        number(m.scroll_height);
        number(m.caption_width);
        number(m.caption_height);
        number(m.small_width);
        number(m.small_height);
        number(m.menu_width);
        number(m.menu_height);
        number(m.padded);
        put("\r\n");
        font("caption", &m.caption);
        font("small", &m.small);
        font("menu", &m.menu);
        font("status", &m.status);
        font("message", &m.message);
        title.height = 0;
        title.face[0] = 0;
        SetLastError(MARK);
        number(SystemParametersInfoForDpi(0x1F, sizeof(title), &title, 0, dpis[i]));
        number((int)GetLastError());
        put("\r\n");
        font("title", &title);
        icons.size = sizeof(icons);
        icons.horizontal = 0;
        icons.vertical = 0;
        icons.wrap = 0;
        icons.font.height = 0;
        icons.font.face[0] = 0;
        SetLastError(MARK);
        number(SystemParametersInfoForDpi(0x2D, sizeof(icons), &icons, 0, dpis[i]));
        number((int)GetLastError());
        number(icons.horizontal);
        number(icons.vertical);
        number(icons.wrap);
        put("\r\n");
        font("icon", &icons.font);
        {
            RECT area = {1, 2, 3, 4};
            SetLastError(MARK);
            number(SystemParametersInfoForDpi(0x30, 0, &area, 0, dpis[i]));
            number((int)GetLastError());
            number(area.right);
            put("\r\n");
        }
    }
}

/* 十進の短い書き方で、一行を溜めて書く。 */
static char row[1024];
static int used;

static void cell(int value) {
    char digits[12];
    int n = 0;
    unsigned rest = value < 0 ? (unsigned)-value : (unsigned)value;
    row[used++] = ' ';
    if (value < 0) {
        row[used++] = '-';
    }
    do {
        digits[n++] = (char)('0' + rest % 10u);
        rest /= 10u;
    } while (rest != 0);
    while (n > 0) {
        row[used++] = digits[--n];
    }
}

static void flush(void) {
    row[used] = 0;
    put(row);
    put("\r\n");
    used = 0;
}

/* DPI で値の変わる寸法と設定を、DPI を一つずつ替えて書く (倍率の式を確かめる)。 */
static void sweep(UINT dpi) {
    static const unsigned char scaled[] = {2, 3, 4, 9, 10, 11, 12, 13, 14, 15, 20, 21, 28, 29, 30, 31, 32, 33, 34, 35, 38, 39, 49, 50, 51, 52, 53, 54, 55, 71, 72, 92};
    METRICS_ m;
    ICONS_ icons;
    unsigned i;
    cell((int)dpi);
    for (i = 0; i < sizeof(scaled); i++) {
        cell(GetSystemMetricsForDpi(scaled[i], dpi));
    }
    flush();
    m.size = sizeof(m);
    if (SystemParametersInfoForDpi(0x29, sizeof(m), &m, 0, dpi)) {
        const LOGFONTW_ *fonts[5] = {&m.caption, &m.small, &m.menu, &m.status, &m.message};
        cell(m.border);
        cell(m.scroll_width);
        cell(m.scroll_height);
        cell(m.caption_width);
        cell(m.caption_height);
        cell(m.small_width);
        cell(m.small_height);
        cell(m.menu_width);
        cell(m.menu_height);
        cell(m.padded);
        for (i = 0; i < 5; i++) {
            cell(fonts[i]->height);
            cell(fonts[i]->width);
        }
    }
    flush();
    icons.size = sizeof(icons);
    if (SystemParametersInfoForDpi(0x2D, sizeof(icons), &icons, 0, dpi)) {
        cell(icons.horizontal);
        cell(icons.vertical);
        cell(icons.wrap);
        cell(icons.font.height);
    }
    flush();
}

void entry(void) {
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("dpimetrics: start\r\n");
    metrics();
    rects();
    parameters();
    {
        static const UINT large[5] = {640, 768, 960, 1536, 9600};
        UINT dpi;
        int i;
        for (dpi = 1; dpi <= 480; dpi++) {
            sweep(dpi);
        }
        for (i = 0; i < 5; i++) {
            sweep(large[i]);
        }
    }
    ExitProcess(42);
}
