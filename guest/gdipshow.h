/*
 * GdipDrawString の描いた画素を書くゲストが共に使う絵。gdiplus.h の後に取り込む。
 *
 * 一つの場合は一行: 名前、状態、背景と違う画素の範囲 (左 上 右 下)、違う画素の場所と値のハッシュ。
 */
#ifndef SAKE_GUEST_GDIPSHOW_H
#define SAKE_GUEST_GDIPSHOW_H

#include "gdipdraw.h"

IMPORT DWORD WINAPI GdipDeleteBrush(GPOBJ brush);

#define WIDTH 240
#define HEIGHT 96
/* 滑らかさの指定の数。 */
#define HINTS 6

static DWORD pixels[HEIGHT][WIDTH];
static GPOBJ graphics, black;
/* 塗り直して調べる、左上からの幅と高さ。 */
static int across = WIDTH, down = HEIGHT;

static inline void fill(DWORD *at, DWORD count, DWORD back) {
    __asm__ volatile("rep stosl" : "+D"(at), "+c"(count) : "a"(back) : "memory");
}

/* 今の絵の並び。GDI+ を終えたら 0 にすると、次の canvas が作り直す。 */
static DWORD shown;

/* 並び `format` の絵を描く先にし、調べる所の画素を全て `back` にする。 */
static inline void canvas(DWORD format, DWORD back) {
    static GPOBJ image;
    int y;
    for (y = 0; y < down; y++) {
        fill(pixels[y], (DWORD)across, back);
    }
    if (shown == format) {
        return;
    }
    shown = format;
    if (graphics != NULL) {
        GdipDeleteGraphics(graphics);
        GdipDisposeImage(image);
    }
    GdipCreateBitmapFromScan0(WIDTH, HEIGHT, WIDTH * 4, format, (PIXEL_BYTE *)pixels, &image);
    GdipGetImageGraphicsContext(image, &graphics);
    GdipSetPageUnit(graphics, PIXELS);
}

/* `at` からの `count` 個の画素の、`back` と違う初めの画素の番号。無ければ `count`。 */
static inline int until_drawn(const DWORD *at, DWORD count, DWORD back) {
    DWORD left = count;
    BYTE equal;
    __asm__ volatile("cmpl %%eax, %%eax\n\trepe scasl\n\tsete %2" : "+D"(at), "+c"(left), "=q"(equal) : "a"(back) : "cc", "memory");
    return (int)(count - left) - (equal ? 0 : 1);
}

/* 今まで調べた所の外に描いていないことを書いてから、調べる所を左上から `width` と `height` にする。 */
static inline void view(int width, int height) {
    static BOOL filled;
    int stray = 0;
    int y;
    for (y = 0; y < HEIGHT; y++) {
        int inside = y < down ? across : 0;
        stray += filled && until_drawn(pixels[y] + inside, (DWORD)(WIDTH - inside), UNSET) != WIDTH - inside;
        fill(pixels[y], WIDTH, UNSET);
    }
    say("outside=");
    say_dec((DWORD)stray);
    end_line();
    filled = TRUE;
    across = width;
    down = height;
}

/* 描いた状態と、`back` と違う画素の範囲と中身。 */
static inline void tell(DWORD status, DWORD back) {
    int left = WIDTH;
    int right = 0;
    int top = HEIGHT;
    int bottom = 0;
    DWORD hash = 0x811c9dc5u;
    int y;
    for (y = 0; y < down; y++) {
        const DWORD *row = pixels[y];
        int x = until_drawn(row, (DWORD)across, back);
        if (x == across) {
            continue;
        }
        left = x < left ? x : left;
        top = y < top ? y : top;
        bottom = y + 1;
        while (x < across) {
            hash = (hash ^ row[x] ^ (DWORD)(y * WIDTH + x)) * 0x01000193u;
            hash ^= hash >> 15;
            x++;
            right = x > right ? x : right;
            if (x < across && row[x] == back) {
                x += until_drawn(row + x, (DWORD)(across - x), back);
            }
        }
    }
    say("=");
    /* Windows は、中の表を初めて作るか広げるときだけ、最後のエラーを 0 にする。いつ広げるかは答えでないので見ない。 */
    SetLastError(MARK);
    say_status(status);
    if (right != 0) {
        say(" ");
        say_dec((DWORD)left);
        say(" ");
        say_dec((DWORD)top);
        say(" ");
        say_dec((DWORD)right);
        say(" ");
        say_dec((DWORD)bottom);
        say(" ");
        say_hex(hash);
    }
    end_line();
}

/* 白い絵に黒で描いた答え。 */
static inline void one(const char *name, DWORD major, DWORD minor, const U16 *text, GPOBJ font, const REAL *rect, GPOBJ format, int hint) {
    DWORD status;
    canvas(ARGB, WHITE);
    GdipSetTextRenderingHint(graphics, hint);
    status = GdipDrawString(graphics, text, -1, font, rect, format, black);
    say(name);
    say(" ");
    say_dec(major);
    say(" ");
    say_dec(minor);
    say(" ");
    say_dec((DWORD)hint);
    tell(status, WHITE);
}

static inline GPOBJ new_font(GPOBJ family, REAL size) {
    GPOBJ font = NULL;
    GdipCreateFont(family, size, 0, PIXELS, &font);
    return font;
}

static inline GPOBJ named(const U16 *name) {
    GPOBJ family = NULL;
    GdipCreateFontFamilyFromName(name, NULL, &family);
    return family;
}

/* 答えを書く先を開き、GDI+ と黒い筆を作る。 */
static inline DWORD show_start(void) {
    DWORD token;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    token = gp_start();
    GdipCreateSolidFill(BLACK, &black);
    return token;
}

#endif
