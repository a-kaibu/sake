/*
 * GDI+ の行の、命令の決めた送り幅の字の並び。
 *
 * 命令の決めた幅の和と、測った幅の和が違うとき、空白と字の間をどう詰めて広げるかを、字の棒の位置から書く。
 * 一行は: 測り方、文章の番号、書体の大きさ、空白の幅、字の幅、棒の画素の列。
 */
#include "gdiplus.h"
#include "gdipbmp.h"
#include "gdipdraw.h"
#include "stripfont.h"

#define WIDTH 800
#define HEIGHT 24
#define SPACES 3
#define LETTERS 3

static const int SPACE[SPACES] = {180, 522, 1230};
static const int LETTER[LETTERS] = {974, 1010, 1074};
static const int SIZE[] = {15, 17, 20};
/* 折り返す行の幅。 */
#define ROOM 200
/* 測り方の数。 */
#define WAYS 10
/* 空白でない字の終わりの行・区切りの中の空白・文字の種類の区切り・改行しない空白・タブ。 */
static const U16 *const TEXT[] = {
    u"LLLLLLLLLLLLLLLLLLLLLLLLLLLLLLLLLLLLLLLL",
    u"LLLLLLLL LLLLLLLLL LLLLLLL",
    u"LLLLLLLLLLLLLLLLLLLL LLLLLLLLLLLLLLLLLLLL LLLLLLLLLLLLLLLLLLLL L",
    u"  LLLLL L LLLLLLLLLLLLLLLLLL  LLLLLLLLLLLLLLLLLL  ",
    u"LLLLLLLLLLLLLLLLLLLL\u3042LLLLLLLLLLLLLLLLLLLLLLLLL\u3042",
    u"\u3042LLLLLLLLLL LLLLLLLLLLLLLLLL LLLLLLL\u3042",
    u"LLLLLLLLLLLLLLL\u6f22\u5b57\u30ab\u30ca\u304b\u306a\u3001LLLLLLLLLLLLLLL LLLLLLLLLLLL\u3042",
    u"LLLLLLLL \u3042\u3042\u3042 LLLLLLLLLLLLLL\u3000LLLLLLLLLLLLLL  \u6f22",
    u"LLLLLLLLLLLLLL\u00a0LLLLLLLLLLLLLL\u00a0\u00a0LLLLLLLLLLLLLLLLLL \u00a0LL",
    u"LLLLLLLLLLLLLLLLLLLL LLLLL\tLLLLLLLLLLLLLLLLLLLLL\t",
};

static DWORD pixels[HEIGHT][WIDTH];
static unsigned char files[SPACES * LETTERS][sizeof STRIPFONT];

/* 空白の幅が `space`、英字の大文字の幅が `letter` の、`index` 番目の書体。 */
static GPOBJ strips(int index, int space, int letter) {
    unsigned char *file = files[index];
    unsigned char *at;
    DWORD i;
    for (i = 0; i < sizeof STRIPFONT; i++) {
        file[i] = STRIPFONT[i];
    }
    at = table(file, "hmtx");
    put_short(at + 4, space);
    put_short(at + 8, letter);
    /* 名前の終わりの 00 を、書体の番号に変える。 */
    at = table(file, "name");
    for (i = 0; i < 256; i++) {
        if (at[i] == 0 && at[i + 1] == '0' && at[i + 2] == 0 && at[i + 3] == '0') {
            at[i + 3] = (unsigned char)('0' + index);
        }
    }
    return family_of(file, sizeof STRIPFONT);
}

void entry(void) {
    /* 測り方: 字を足すだけの活字と既定、行に割り付ける活字と既定、折り返して左・真ん中・右に寄せる活字と既定。 */
    GPOBJ formats[WAYS];
    static const REAL STOP[1] = {0x43960000};
    DWORD token;
    GPOBJ image;
    GPOBJ graphics;
    GPOBJ black = NULL;
    int space;
    int letter;
    DWORD size;
    DWORD way;
    DWORD text;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    token = gp_start();
    graphics = strip_canvas(pixels[0], WIDTH, HEIGHT, &image);
    GdipCreateSolidFill(BLACK, &black);
    for (way = 0; way < WAYS; way++) {
        formats[way] = new_format(way % 2 == 0, NO_CLIP | (way < 4 ? NO_WRAP : 0) | (way < 2 ? 0 : ALWAYS_LAID));
        GdipSetStringFormatAlign(formats[way], way < 4 ? 0 : way / 2 - 2);
        GdipSetStringFormatTrimming(formats[way], 0);
        GdipSetStringFormatTabStops(formats[way], 0, 1, STOP);
    }
    for (space = 0; space < SPACES; space++) {
        for (letter = 0; letter < LETTERS; letter++) {
            GPOBJ family = strips(space * LETTERS + letter, SPACE[space], LETTER[letter]);
            for (size = 0; size < sizeof SIZE / sizeof SIZE[0]; size++) {
                GPOBJ font = NULL;
                GdipCreateFont(family, part(SIZE[size], 0), 0, PIXELS, &font);
                for (way = 0; way < WAYS; way++) {
                    for (text = 0; text < sizeof TEXT / sizeof TEXT[0]; text++) {
                        REAL at[4] = {0x41200000, 0, 0, 0};
                        DWORD *row = pixels[ROW];
                        DWORD last = WHITE;
                        int x;
                        /* 折り返す行は、空白のある文章と種類の変わる文章だけ。 */
                        if (way > 3 && (text < 2 || text == 4 || text > 7)) {
                            continue;
                        }
                        at[2] = part(way < 4 ? 0 : ROOM, 0);
                        GdipDrawString(graphics, TEXT[text], -1, font, at, formats[way], black);
                        say("pace ");
                        say_dec(way);
                        say(" ");
                        say_dec(text);
                        say(" ");
                        say_dec((DWORD)SIZE[size]);
                        say(" ");
                        say_dec((DWORD)SPACE[space]);
                        say(" ");
                        say_dec((DWORD)LETTER[letter]);
                        for (x = 0; x < WIDTH; x++) {
                            if (row[x] != last) {
                                last = row[x];
                                if (last != WHITE) {
                                    say(" ");
                                    say_dec((DWORD)x);
                                }
                            }
                            row[x] = WHITE;
                        }
                        end_line();
                    }
                }
                GdipDeleteFont(font);
            }
        }
    }
    GdiplusShutdown(token);
    gp_flush();
    ExitProcess(42);
}
