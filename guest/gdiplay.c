/*
 * GDI+ の文章の割り付け: 折り返し・削り方・行の数・タブ・& の格子。
 *
 * em の細かさより大きい字は、行に割り付ける測り方で測られる。大きさを 2048 にすると、その測り方の整数の幅がそのまま答えに出る。
 */
#include "gdiplus.h"
#include "gdiptext.h"
#include "mixedfont.h"

/* 大きさ 2048。 */
#define SIZE 0x45000000u
#define NO_WRAP 0x1000u
#define LINE_LIMIT 0x2000u
#define NO_CLIP 0x4000u
#define TRAILING 0x800u
#define MOST 24u
#define PICKS 40u

static GPOBJ graphics, font;

typedef struct {
    const U16 *letters;
    DWORD kinds;
    DWORD seed;
    DWORD count;
    /* 0: 折り返しと削り方、1: 後ろの空白も測る、2: 折り返さないタブ、3: 折り返さない & */
    int about;
} GRID;

static DWORD below(DWORD limit) {
    return next_random() % limit;
}

/* 一つの場合: 並べ方の番号・長方形の大きさ・字の番号と、測った答え。 */
static void one(const GRID *grid) {
    U16 text[MOST];
    REAL rect[4] = {0, 0, 0, 0};
    REAL stops[3];
    BOOL typographic = below(2) != 0;
    DWORD length = 1 + below(below(4) == 0 ? MOST : 12);
    DWORD flags = NO_CLIP;
    DWORD align = below(4) == 0 ? below(3) : 0;
    DWORD trimming = 0;
    DWORD hotkey = 0;
    DWORD tabs = 0;
    int first = 0;
    int width = 1 + (int)below(below(3) == 0 ? 3000 : 16000);
    int height = below(2) == 0 ? 0 : 1 + (int)below(11000);
    DWORD i;
    GPOBJ format;
    for (i = 0; i < length; i++) {
        text[i] = grid->letters[below(grid->kinds)];
    }
    if (grid->about == 0) {
        trimming = below(6);
        if (trimming == 5) {
            /* 道の削り方では、一字も入らない幅・二行目から後ろの行・U+000D のある行が別の規則になる。字の入る幅の、初めの行だけを測る。 */
            width += 2800;
            height %= 2800;
            for (i = 0; i < length; i++) {
                text[i] = text[i] == 0x0d ? 0x3002 : text[i];
            }
        }
        flags |= below(5) == 0 ? NO_WRAP : 0;
        flags |= below(5) == 0 ? LINE_LIMIT : 0;
    } else if (grid->about == 1) {
        flags |= TRAILING;
    } else {
        flags |= below(2) == 0 ? TRAILING : 0;
        if (below(2) == 0) {
            width = 0;
        } else {
            flags |= NO_WRAP;
        }
        if (grid->about == 2) {
            tabs = below(4);
            first = below(2) == 0 ? 0 : (int)below(3000);
        } else {
            hotkey = below(3);
        }
    }
    format = new_format(typographic, typographic ? flags | 4u : flags);
    GdipSetStringFormatTrimming(format, trimming);
    GdipSetStringFormatAlign(format, align);
    GdipSetStringFormatHotkeyPrefix(format, hotkey);
    for (i = 0; i < tabs; i++) {
        stops[i] = part(1 + (int)below(6000), 0);
    }
    GdipSetStringFormatTabStops(format, part(first, 0), (int)tabs, stops);
    rect[2] = part(width, 0);
    rect[3] = part(height, 0);
    say(typographic ? "t" : "g");
    say_dec(align);
    say_dec(trimming);
    say_dec(hotkey);
    say_words(&flags, 1);
    say(" ");
    say_dec((DWORD)width);
    say(" ");
    say_dec((DWORD)height);
    for (i = 0; i < length; i++) {
        say(i == 0 ? " " : ",");
        say_dec(text[i]);
    }
    say("=");
    say_measured(graphics, text, (int)length, font, rect, format);
    GdipDeleteStringFormat(format);
}

void entry(void) {
    static const U16 PLAIN[] = u"abcW1  -,\\/.\u4e00\u3042\n";
    static const U16 KINDS[] = u"a1\u4e00\u3041\u3001\u300c!%-\"$\u2002\u2024,/\u00a0\u2014  \u3000";
    static const U16 HARD[] = u"ab\u4e00\u3042  \u3000\u2003\u2009\u00a0\u2013\u2014\u2026\u2010\u3001\u300d\r";
    static const U16 PROSE[] = u"\u4e00\u3042\u30a2\u30fc\u3041\u3001\u3002\u300c\u300d\uff01\uff1f\u30fb\u2015\uff5e\u301c\u2026a1 ,\u3000\n";
    static const U16 TABS[] = u"abW \t\t\u4e00\u3042\n";
    static const U16 MARKS[] = u"abW &&&\u4e00\u3042";
    static const GRID GRIDS[] = {
        {PLAIN, sizeof PLAIN / 2 - 1, 11, 260, 0}, {PLAIN, sizeof PLAIN / 2 - 1, 12, 160, 1},
        {KINDS, sizeof KINDS / 2 - 1, 13, 320, 0}, {HARD, sizeof HARD / 2 - 1, 14, 320, 0},
        {PROSE, sizeof PROSE / 2 - 1, 15, 320, 0}, {TABS, sizeof TABS / 2 - 1, 16, 160, 2},
        {MARKS, sizeof MARKS / 2 - 1, 17, 160, 3},
    };
    DWORD token;
    DWORD i;
    DWORD j;
    GPOBJ image;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    token = gp_start();
    graphics = new_canvas(&image);
    GdipCreateFont(family_of(MIXEDFONT, sizeof MIXEDFONT), SIZE, 0, PIXELS, &font);
    SetLastError(MARK);
    for (i = 0; i < sizeof GRIDS / sizeof GRIDS[0]; i++) {
        gp_seed = GRIDS[i].seed;
        for (j = 0; j < GRIDS[i].count; j++) {
            one(&GRIDS[i]);
        }
    }
    GdiplusShutdown(token);
    gp_flush();
    ExitProcess(42);
}
