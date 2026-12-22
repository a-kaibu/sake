/*
 * GDI+ の文章の大きさの丸め: 書体の寸法・送り幅・大きさ・単位・描く先の倍率・太字の組。
 *
 * 書体は作った書体の寸法と送り幅を疑似乱数で書き換えたもの。表の検査の和は直さない (Windows も sake も確かめない)。
 */
#include "gdiplus.h"
#include "gdiptext.h"
#include "mixedfont.h"

#define FONTS 60
#define TEXTS 8
/* 書体のファイルを置く場所。GDI+ は渡した番地ごとに中身を覚えるので、書体ごとに別の番地に置く。 */
static unsigned char files[FONTS][sizeof MIXEDFONT];

static DWORD below(DWORD limit) {
    return next_random() % limit;
}

/* 寸法と送り幅を書き換える。 */
static void vary(unsigned char *file) {
    int em = below(3) == 0 ? (int)(16u << below(11)) : 16 + (int)below(4000);
    int ascent = 1 + (int)below((DWORD)em * 3 / 2);
    int descent = (int)below((DWORD)em / 2 + 1);
    int gap = below(2) == 0 ? 0 : (int)below((DWORD)em / 2 + 1);
    unsigned char *head = table(file, "hhea");
    int glyphs;
    int i;
    put_short(table(file, "head") + 18, em);
    put_short(head + 4, ascent);
    put_short(head + 6, -descent);
    put_short(head + 8, gap);
    glyphs = head[34] * 256 + head[35];
    head = table(file, "OS/2");
    put_short(head + 68, ascent);
    put_short(head + 70, -descent);
    put_short(head + 72, gap);
    put_short(head + 74, ascent);
    put_short(head + 76, descent);
    head = table(file, "hmtx");
    say("font");
    for (i = 0; i < glyphs; i++) {
        int width = 1 + (int)below((DWORD)em * 2);
        put_short(head + 4 * i, width);
        say(" ");
        say_dec((DWORD)width);
    }
    say(" /");
    say_dec((DWORD)em);
    say(" ");
    say_dec((DWORD)ascent);
    say(" ");
    say_dec((DWORD)descent);
    say(" ");
    say_dec((DWORD)gap);
    end_line();
}

/* 大きさ・単位・倍率・位置を選んだ一つの文章。 */
static void one(GPOBJ graphics, GPOBJ family) {
    static const U16 LETTERS[] = u"abcW1  \u4e00\u3042";
    U16 text[8];
    REAL rect[4];
    DWORD length = 1 + below(8);
    BOOL typographic = below(2) != 0;
    DWORD flags = below(2) == 0 ? 0 : 0x5000;
    DWORD align = below(3);
    DWORD line = below(3);
    DWORD page = PIXELS;
    DWORD unit = PIXELS;
    DWORD style = below(3) == 0 ? 1 : 0;
    int scale = 256;
    REAL size = part(1 + (int)below(below(3) == 0 ? 400 : 6000), below(2) == 0 ? 6 : 4);
    GPOBJ font = NULL;
    GPOBJ format;
    DWORD i;
    if (below(3) == 0) {
        page = 1 + below(6);
        unit = below(7);
        unit = unit == 1 ? 3 : unit;
        scale = page == 1 || below(2) == 0 ? 256 : 1 + (int)below(1000);
    }
    for (i = 0; i < length; i++) {
        text[i] = LETTERS[below(below(2) == 0 ? 9 : 5)];
    }
    for (i = 0; i < 4; i++) {
        rect[i] = i < 2 ? part((int)below(2000) - 1000, 3) : (below(3) == 0 ? 0 : part((int)below(60000), 5));
    }
    GdipSetPageUnit(graphics, (int)page);
    GdipSetPageScale(graphics, part(scale, 8));
    GdipCreateFont(family, size, (int)style, (int)unit, &font);
    format = new_format(typographic, typographic ? flags | 4u : flags);
    GdipSetStringFormatTrimming(format, 0);
    GdipSetStringFormatAlign(format, align);
    GdipSetStringFormatLineAlign(format, line);
    say(typographic ? "t" : "g");
    say_dec(align);
    say_dec(line);
    say_dec(page);
    say_dec(unit);
    say_dec(style);
    say(" ");
    say_dec((DWORD)scale);
    say_words(&flags, 1);
    say_words(&size, 1);
    say_words(rect, 4);
    for (i = 0; i < length; i++) {
        say(i == 0 ? " " : ",");
        say_dec(text[i]);
    }
    say("=");
    say_measured(graphics, text, (int)length, font, rect, format);
    GdipDeleteStringFormat(format);
    GdipDeleteFont(font);
}

void entry(void) {
    DWORD token;
    DWORD i;
    DWORD j;
    GPOBJ image;
    GPOBJ graphics;
    GPOBJ family;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    token = gp_start();
    graphics = new_canvas(&image);
    for (i = 0; i < FONTS; i++) {
        for (j = 0; j < sizeof MIXEDFONT; j++) {
            files[i][j] = MIXEDFONT[j];
        }
        vary(files[i]);
        family = family_of(files[i], sizeof MIXEDFONT);
        SetLastError(MARK);
        for (j = 0; j < TEXTS; j++) {
            one(graphics, family);
        }
    }
    GdiplusShutdown(token);
    gp_flush();
    ExitProcess(42);
}
