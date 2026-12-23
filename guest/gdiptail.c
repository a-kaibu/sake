/*
 * 測った幅より広くなる行の、詰める画素の数。終わりの字の塗る所が、送り幅の中に収まる書体とはみ出す書体で違う。
 *
 * 一行は: 測り方、送り幅、塗る所の右の端 (em の 1/2048)、書体の大きさ、画素の列 (塗った所の始まりと終わり)。
 */
#include "gdiplus.h"
#include "gdipshow.h"
#include "stripfont.h"
#include "drawfont.h"

#define STRIPS 18
#define SPILLS 8

static unsigned char files[STRIPS][sizeof STRIPFONT];
static unsigned char drawn[SPILLS][sizeof DRAWFONT];

static void copied(unsigned char *to, const unsigned char *from, DWORD size) {
    DWORD i;
    for (i = 0; i < size; i++) {
        to[i] = from[i];
    }
}

/* 英字の大文字の、送り幅が `advance`、塗る所の右の端が `ink` の、`index` 番目の書体。 */
static GPOBJ strip(int index, int advance, int ink) {
    unsigned char *file = files[index];
    unsigned char *at;
    int i;
    copied(file, STRIPFONT, sizeof STRIPFONT);
    put_short(table(file, "hmtx") + 8, advance);
    at = table(file, "glyf");
    for (i = 0; i < 200; i++) {
        int step = (signed char)at[i] * 256 + at[i + 1];
        if (step == 100 || step == -100) {
            put_short(at + i, step < 0 ? -ink : ink);
            i++;
        }
    }
    at = table(file, "name");
    for (i = 0; i < 256; i++) {
        if (at[i] == 0 && at[i + 1] == '0' && at[i + 2] == 0 && at[i + 3] == '0') {
            at[i + 1] = (unsigned char)('0' + index / 10);
            at[i + 3] = (unsigned char)('0' + index % 10);
        }
    }
    return family_of(file, sizeof STRIPFONT);
}

/* 今の絵の、一番下の塗った行の塗った所。 */
static void spans(void) {
    int x = 0;
    int y;
    for (y = down - 1; y > 0 && until_drawn(pixels[y], (DWORD)across, WHITE) == across; y--) {
    }
    say("=");
    while (x < across) {
        x += until_drawn(pixels[y] + x, (DWORD)(across - x), WHITE);
        if (x == across) {
            break;
        }
        say(" ");
        say_dec((DWORD)x);
        while (x < across && pixels[y][x] != WHITE) {
            x++;
        }
        say(" ");
        say_dec((DWORD)x);
    }
    end_line();
}

static void row(const char *name, int advance, int ink, int size, int hint, const U16 *text, GPOBJ font, const REAL *at, GPOBJ format) {
    canvas(ARGB, WHITE);
    GdipSetTextRenderingHint(graphics, hint);
    GdipDrawString(graphics, text, -1, font, at, format, black);
    say(name);
    say(" ");
    say_dec((DWORD)advance);
    say(" ");
    say_dec((DWORD)ink);
    say(" ");
    say_dec((DWORD)size);
    say(" ");
    say_dec((DWORD)hint);
    spans();
}

void entry(void) {
    static const int WIDE[STRIPS][2] = {
        {936, 852}, {771, 141}, {1049, 1013}, {1143, 1173}, {1078, 1116}, {961, 1065}, {813, 883}, {751, 830}, {702, 489},
        {733, 654}, {811, 433}, {859, 733}, {1201, 1182}, {1295, 1240}, {752, 400}, {843, 400}, {1077, 400}, {1155, 400},
    };
    static const int EM[] = {64, 60, 50, 33};
    static const REAL AT[4] = {0x41200000, 0x41200000, 0, 0};
    static const REAL FAR[4] = {0x42a00000, 0x41200000, 0, 0};
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    DWORD token = show_start();
    GPOBJ summed = new_format(TRUE, NO_CLIP | NO_WRAP);
    GPOBJ laid = new_format(FALSE, ALWAYS_LAID | NO_CLIP);
    int index;
    int size;
    view(WIDTH, 48);
    for (index = 0; index < STRIPS; index++) {
        GPOBJ family = strip(index, WIDE[index][0], WIDE[index][1]);
        for (size = 9; size < 34; size++) {
            GPOBJ font = new_font(family, part(size, 0));
            row("summed", WIDE[index][0], WIDE[index][1], size, 1, u"LLLLLLLLLLLL", font, AT, summed);
            row("laid", WIDE[index][0], WIDE[index][1], size, 5, u"LL", font, AT, laid);
            GdipDeleteFont(font);
        }
    }
    view(128, 80);
    for (index = 0; index < SPILLS; index++) {
        int advance = 32 + index * 68;
        unsigned char *at;
        GPOBJ family;
        int i;
        copied(drawn[index], DRAWFONT, sizeof DRAWFONT);
        at = table(drawn[index], "hmtx");
        for (i = 0; i < 9; i++) {
            if (at[4 * i] == 8 && at[4 * i + 1] == 0) {
                put_short(at + 4 * i, advance);
            }
        }
        family = family_of(drawn[index], sizeof DRAWFONT);
        for (size = 0; size < 4; size++) {
            GPOBJ font = new_font(family, part(EM[size], 0));
            row("spill", advance, 544, EM[size], 1, u"FF", font, FAR, summed);
            GdipDeleteFont(font);
        }
    }
    view(WIDTH, HEIGHT);
    GdiplusShutdown(token);
    gp_flush();
    ExitProcess(42);
}
