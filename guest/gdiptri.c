/* 自作書体の三角形の太字を、頂点の異なる普通の字と比べる。 */
#include "gdiplus.h"
#include "gdipshow.h"
#include "drawfont.h"

static unsigned char file[sizeof DRAWFONT];

/* DRAWFONT の A..E は少なくとも 32 バイト、F,G は 34 バイト以上ある。
 * 32 画素で書体の 64 単位が 1 画素。左下、頂点、右下の順に置く。
 * split なら頂点のすぐ右にもう一点を置く。 */
static void shape(int letter, int width, int shift, int extra, BOOL split) {
    int id = 2 + letter - 'A';
    unsigned char *loc = table(file, "loca") + 4 * id;
    unsigned char *g = table(file, "glyf") + 256 * loc[2] + loc[3];
    int count = split ? 4 : 3;
    int x[] = {128, 128 + width * 32 + shift, 128 + width * 64 + extra, 0};
    int y[] = {0, 1024, 0, 0};
    int i;
    if (split) {
        x[3] = x[2];
        x[2] = x[1] + 64;
        y[2] = 1024;
    }
    put_short(table(file, "hmtx") + 4 * id, 2048);
    put_short(table(file, "hmtx") + 4 * id + 2, x[0]);
    put_short(g, 1);
    put_short(g + 2, x[0]);
    put_short(g + 4, 0);
    put_short(g + 6, x[count - 1]);
    put_short(g + 8, y[1]);
    put_short(g + 10, count - 1);
    put_short(g + 12, 0);
    for (i = 0; i < count; i++) {
        g[14 + i] = 1;
        put_short(g + 14 + count + 2 * i, x[i] - (i ? x[i - 1] : 0));
        put_short(g + 14 + 3 * count + 2 * i, y[i] - (i ? y[i - 1] : 0));
    }
}

static DWORD bold[48][48];

static void draw(int width, int hint, int letter, GPOBJ font, GPOBJ format, BOOL save) {
    static const REAL at[4] = {0x41200000, 0x41200000, 0, 0};
    U16 text[] = {(U16)letter, 0};
    char label[] = {(char)letter, 0};
    int x, y;
    one(label, (DWORD)width, save, text, font, at, format, hint);
    for (y = 0; y < down; y++) {
        for (x = 0; x < across; x++) {
            if (save) {
                bold[y][x] = pixels[y][x];
            } else if (bold[y][x] != pixels[y][x]) {
                say("diff ");
                say_dec((DWORD)x);
                say(" ");
                say_dec((DWORD)y);
                say(" ");
                say_hex(bold[y][x]);
                say(" ");
                say_hex(pixels[y][x]);
                end_line();
            }
        }
    }
}

void entry(void) {
    DWORD token, i;
    GPOBJ family, format, regular, heavy = NULL;
    int hint;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    say("gdiptri: start");
    end_line();
    token = show_start();
    for (i = 0; i < sizeof DRAWFONT; i++) {
        file[i] = DRAWFONT[i];
    }
    shape('A', 16, 0, 0, FALSE);
    shape('B', 16, 34, 64, FALSE);
    shape('C', 16, 32, 64, FALSE);
    shape('D', 4, 0, 0, FALSE);
    shape('E', 4, 43, 64, FALSE);
    shape('F', 16, 0, 64, TRUE);
    shape('G', 4, 0, 64, TRUE);
    family = family_of(file, sizeof DRAWFONT);
    format = new_format(TRUE, NO_CLIP | NO_WRAP);
    regular = new_font(family, part(32, 0));
    GdipCreateFont(family, part(32, 0), 1, PIXELS, &heavy);
    view(48, 48);
    for (hint = 3; hint <= 5; hint++) {
        draw(16, hint, 'A', heavy, format, TRUE);
        draw(16, hint, hint == 5 ? 'F' : 'B', regular, format, FALSE);
        if (hint != 5) {
            draw(16, hint, 'C', regular, format, FALSE);
        }
        draw(4, hint, 'D', heavy, format, TRUE);
        draw(4, hint, hint == 5 ? 'G' : 'E', regular, format, FALSE);
    }
    view(WIDTH, HEIGHT);
    GdipDeleteFont(heavy);
    GdipDeleteFont(regular);
    GdipDeleteStringFormat(format);
    GdipDeleteFontFamily(family);
    GdipDeleteBrush(black);
    GdiplusShutdown(token);
    gp_flush();
    ExitProcess(42);
}
