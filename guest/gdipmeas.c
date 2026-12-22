/*
 * GDI+ の GdipMeasureString の引数・旗・書式・長方形の端の値と、MS ゴシックの三つの面の文章。
 */
#include "gdiplus.h"
#include "gdiptext.h"
#include "mixedfont.h"

/* 大きさ 20 画素。 */
#define SIZE 0x41a00000u
#define NO_CLIP 0x4000u

static const REAL FREE[4] = {0, 0, 0, 0};
/* 左 3、上 5、幅と高さ 50。 */
static const REAL SQUARE[4] = {0x40400000, 0x40a00000, 0x42480000, 0x42480000};
static const U16 LATIN[] = u"ab c ";
static const U16 MIXED[] = u"a\u4e00b c ";

static GPOBJ graphics, font;

/* `<名前> <番号> <番号>=<測った答え>`。 */
static void one(const char *name, DWORD major, DWORD minor, const U16 *text, int length, const REAL *rect, GPOBJ format) {
    say(name);
    say(" ");
    say_dec(major);
    say(" ");
    say_dec(minor);
    say("=");
    say_measured(graphics, text, length, font, rect, format);
}

static void nulls(void) {
    REAL bounds[4] = {UNSET, UNSET, UNSET, UNSET};
    int fitted = 0x55;
    int lines = 0x55;
    GPOBJ kept = font;
    say("null text=");
    say_measured(graphics, NULL, 3, font, FREE, NULL);
    say("null rect=");
    say_measured(graphics, LATIN, 3, font, NULL, NULL);
    say("null font=");
    say_measured(graphics, LATIN, 3, NULL, FREE, NULL);
    say("null graphics=");
    say_measured(NULL, LATIN, 3, kept, FREE, NULL);
    say("null bounds=");
    say_status(GdipMeasureString(graphics, LATIN, 3, font, FREE, NULL, NULL, &fitted, &lines));
    say_words((const DWORD *)&fitted, 1);
    say_words((const DWORD *)&lines, 1);
    end_line();
    say("null counts=");
    say_status(GdipMeasureString(graphics, LATIN, 3, font, FREE, NULL, bounds, NULL, NULL));
    say_words(bounds, 4);
    end_line();
}

static void flags_and_styles(void) {
    /* 向き (1 と 2) の他の旗。 */
    static const DWORD FLAGS[] = {0, 4, 8, 0x20, 0x400, 0x800, 0x1000, 0x2000, 0x4000, 0x8000, 0x7000, 0x40000000, 0x80000000};
    DWORD i;
    DWORD kind;
    GPOBJ kept = font;
    GPOBJ format;
    for (kind = 0; kind < 2; kind++) {
        for (i = 0; i < sizeof FLAGS / sizeof FLAGS[0]; i++) {
            format = new_format(kind != 0, FLAGS[i]);
            GdipSetStringFormatTrimming(format, 0);
            one("flag free", kind, i, LATIN, 5, FREE, format);
            one("flag free mixed", kind, i, MIXED, 6, FREE, format);
            one("flag square", kind, i, LATIN, 5, SQUARE, format);
            one("flag square mixed", kind, i, MIXED, 6, SQUARE, format);
            GdipDeleteStringFormat(format);
        }
    }
    for (i = 0; i < 18; i++) {
        GPOBJ family = NULL;
        GdipGetFamily(kept, &family);
        GdipCreateFont(family, SIZE, (int)i, PIXELS, &font);
        one("style", i, 0, LATIN, 5, FREE, NULL);
        one("style", i, 1, MIXED, 6, SQUARE, NULL);
        GdipDeleteFont(font);
    }
    font = kept;
}

static void rects(void) {
    static const REAL EDGES[] = {0x80000000, 0xbf800000, 0xc2c80000, 0x3dcccccd, 0x00000001, 0x7fc00000, 0x7f800000, 0xff800000,
                                 0x4f000000, 0x60000000, 0x41900000, 0x42000000, 0x49742400, 0x4b189680, 0x4c000000};
    DWORD side;
    DWORD i;
    DWORD kind;
    DWORD trimming;
    for (side = 0; side < 4; side++) {
        for (i = 0; i < sizeof EDGES / sizeof EDGES[0]; i++) {
            for (kind = 0; kind < 4; kind++) {
                REAL rect[4] = {0x40400000, 0x40a00000, 0x42480000, 0x42480000};
                GPOBJ format = new_format(FALSE, (kind & 2) != 0 ? NO_CLIP : 0);
                rect[side] = EDGES[i];
                GdipSetStringFormatTrimming(format, 0);
                GdipSetStringFormatAlign(format, side & 1);
                GdipSetStringFormatLineAlign(format, 2);
                one("rect", side * 100 + i, kind, (kind & 1) != 0 ? MIXED : LATIN, (kind & 1) != 0 ? 6 : 5, rect, format);
                GdipDeleteStringFormat(format);
            }
        }
    }
    for (trimming = 0; trimming < 6; trimming++) {
        for (i = 0; i < sizeof EDGES / sizeof EDGES[0]; i++) {
            for (kind = 0; kind < 4; kind++) {
                REAL rect[4] = {0, 0, 0x42200000, 0x42200000};
                GPOBJ format = new_format(FALSE, NO_CLIP | ((kind & 1) != 0 ? 0x2000u : 0) | (trimming == 5 ? 0x1000u : 0));
                rect[(kind & 2) != 0 ? 2 : 3] = EDGES[i];
                GdipSetStringFormatTrimming(format, trimming);
                GdipSetStringFormatAlign(format, kind >> 1);
                one("trim", trimming * 100 + i, kind, u"\u4e00\u3042a bc\u4e00", 7, rect, format);
                GdipDeleteStringFormat(format);
            }
        }
    }
}

static void gothic(void) {
    static const U16 NAMES[3][16] = {u"MS Gothic", u"MS PGothic", u"MS UI Gothic"};
    static const REAL SIZES[] = {0x41000000, 0x41300000, 0x41680000, 0x41880000, 0x41a00000, 0x41b80000, 0x41d00000, 0x42000000, 0x42c80000, 0x43960000};
    static const U16 PROSE[] = u"\u300c\u6b8a\u5ddd\u82f1\u8a9e\u3001\u5b57\u3092\u3000\u6e2c\u308b\u2026\u2015\u2015\u3002\u300d\n\u3053\u3093\u306b\u3061\u306f\uff01";
    DWORD i;
    DWORD j;
    DWORD unit;
    for (i = 0; i < 3; i++) {
        GPOBJ family = NULL;
        GdipCreateFontFamilyFromName(NAMES[i], NULL, &family);
        for (j = 0; j < sizeof SIZES / sizeof SIZES[0]; j++) {
            REAL rect[4] = {0, 0, 0x43160000, 0x43480000};
            GPOBJ format = new_format(FALSE, 0);
            unit = j % 3 == 0 ? 3 : PIXELS;
            GdipSetStringFormatTrimming(format, 1 + j % 4);
            GdipCreateFont(family, SIZES[j], (int)(j % 2), (int)unit, &font);
            one("gothic", i, j, u"AVAfi fl To.", 12, FREE, NULL);
            one("gothic", i, j, u"ii \uff71 WW", 7, FREE, NULL);
            one("gothic", i, j, PROSE, -1, FREE, NULL);
            one("gothic", i, j, PROSE, -1, rect, format);
            GdipDeleteFont(font);
            GdipDeleteStringFormat(format);
        }
    }
}

/* 太字の印 (fsSelection・太さ・macStyle) を替えた書体の、太字と普通の字。 */
static void bold_faces(void) {
    static const int MARKS[][3] = {{0, 400, 0}, {0x20, 400, 0}, {0, 400, 1}, {0, 700, 0}, {0, 900, 0}, {0, 0, 0}, {0, 1, 0}, {0, 7, 0}, {0, 401, 0},
                                   {0, 500, 0}, {0, 549, 0}, {0, 550, 0}, {0, 551, 0}, {0, 599, 0}, {0, 600, 0}, {0, 601, 0}, {0, 650, 0}, {0, 699, 0}, {1, 400, 0}, {1, 700, 0}, {0x21, 400, 0}, {0x200, 400, 0},
                                   {0, 8, 0}, {0, 9, 0}, {0, 10, 0}, {0, 99, 0}, {0, 100, 0}, {0, 200, 0}, {0, 250, 0}, {0, 300, 0}, {0, 349, 0}, {0, 350, 0}, {0, 351, 0}, {0, 399, 0}, {0, 501, 0}, {0, 505, 0}, {0, 530, 0}, {0, 540, 0}, {0, 545, 0}, {0, 1000, 0}};
    static unsigned char files[sizeof MARKS / sizeof MARKS[0]][sizeof MIXEDFONT];
    GPOBJ family;
    DWORD i;
    DWORD j;
    DWORD style;
    for (i = 0; i < sizeof MARKS / sizeof MARKS[0]; i++) {
        for (j = 0; j < sizeof MIXEDFONT; j++) {
            files[i][j] = MIXEDFONT[j];
        }
        put_short(table(files[i], "OS/2") + 62, MARKS[i][0]);
        put_short(table(files[i], "OS/2") + 4, MARKS[i][1]);
        put_short(table(files[i], "head") + 44, MARKS[i][2]);
        family = family_of(files[i], sizeof MIXEDFONT);
        for (style = 0; style < 4; style++) {
            GdipCreateFont(family, SIZE, (int)style, PIXELS, &font);
            one("face", i, style, LATIN, 5, FREE, NULL);
            one("face", i, style, MIXED, 6, FREE, NULL);
            GdipDeleteFont(font);
        }
    }
}

/* 大きさごとの、タブの位置の丸め。 */
static void tabs(void) {
    static const REAL SIZES[] = {SIZE, 0x4154cccd, 0x42f6e979};
    static const REAL STOPS[][4] = {
        {0, 0x41f00000, 0x420ccccd, 0x40e00000}, {0x4048f5c3, 0x41f1eb85, 0x3f000000, 0x41a66666},
        {0x40e00000, 0, 0x41200000, 0x3a83126f}, {0x3dcccccd, 0x3c23d70a, 0, 0}, {0x41200000, 0x41200000, 0x41200000, 0},
    };
    GPOBJ family = family_of(MIXEDFONT, sizeof MIXEDFONT);
    DWORD i;
    DWORD j;
    DWORD count;
    for (i = 0; i < sizeof SIZES / sizeof SIZES[0]; i++) {
        GdipCreateFont(family, SIZES[i], 0, PIXELS, &font);
        for (j = 0; j < sizeof STOPS / sizeof STOPS[0]; j++) {
            for (count = 0; count < 4; count++) {
                GPOBJ format = new_format((j & 1) != 0, NO_CLIP);
                GdipSetStringFormatTabStops(format, STOPS[j][0], (int)count, STOPS[j] + 1);
                one("tab", i * 100 + j, count, u"\ta", 2, FREE, format);
                one("tab", i * 100 + j, count, u"ab\ta\t\tb", 7, FREE, format);
                GdipDeleteStringFormat(format);
            }
        }
        GdipDeleteFont(font);
    }
}

/* 描き方の質を替えても、大きさは変わらないか。 */
static void hints(void) {
    static const REAL SIZES[] = {0x41300000, 0x41500000, 0x41a40000};
    GPOBJ family = NULL;
    DWORD hint;
    DWORD i;
    GdipCreateFontFamilyFromName(u"MS PGothic", NULL, &family);
    for (hint = 0; hint < 6; hint++) {
        GdipSetTextRenderingHint(graphics, (int)hint);
        for (i = 0; i < sizeof SIZES / sizeof SIZES[0]; i++) {
            GdipCreateFont(family, SIZES[i], (int)(i % 2), PIXELS, &font);
            one("hint", hint, i, u"AVAfi mmii", 10, FREE, NULL);
            one("hint", hint, i, u"\u6b8amm\u5dddii\u3001", 7, SQUARE, NULL);
            GdipDeleteFont(font);
        }
    }
}

void entry(void) {
    DWORD token;
    int length;
    GPOBJ image;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    token = gp_start();
    graphics = new_canvas(&image);
    GdipCreateFont(family_of(MIXEDFONT, sizeof MIXEDFONT), SIZE, 0, PIXELS, &font);
    SetLastError(MARK);
    nulls();
    for (length = -3; length < 6; length++) {
        one("length", (DWORD)(length + 3), 0, LATIN, length, SQUARE, NULL);
        one("length", (DWORD)(length + 3), 1, MIXED, length, SQUARE, NULL);
    }
    flags_and_styles();
    rects();
    gothic();
    hints();
    bold_faces();
    tabs();
    GdiplusShutdown(token);
    gp_flush();
    ExitProcess(42);
}
