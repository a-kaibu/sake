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
    char face[32];
} LOGFONTA_;

typedef struct {
    UINT size;
    int border, scroll_width, scroll_height, caption_width, caption_height;
    LOGFONTA_ caption;
    int small_width, small_height;
    LOGFONTA_ small;
    int menu_width, menu_height;
    LOGFONTA_ menu, status, message;
    int padded;
} METRICS_;

typedef struct {
    UINT size;
    int horizontal, vertical, wrap;
    LOGFONTA_ font;
} ICONS_;

static const UINT dpis[6] = {96, 120, 144, 192, 50, 0};

static void number(int value) {
    put(" ");
    put_hex((DWORD)value);
}

static void metrics(void) {
    int index, i;
    for (index = 0; index <= 100; index++) {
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

static void font(const char *name, const LOGFONTA_ *f) {
    put(name);
    number(f->height);
    number(f->width);
    number(f->weight);
    number(f->charset);
    number(f->quality);
    number(f->pitch);
    put(" ");
    put(f->face);
    put("\r\n");
}

static void parameters(void) {
    int i;
    for (i = 0; i < 6; i++) {
        METRICS_ m;
        ICONS_ icons;
        LOGFONTA_ title;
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

void entry(void) {
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("dpimetrics: start\r\n");
    metrics();
    rects();
    parameters();
    ExitProcess(42);
}
