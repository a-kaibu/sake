/*
 * 書体の表 (LTSH) が比例し始める大きさを決める、仮名の送り幅。
 *
 * 一行は: 書体の番号、大きさ、文字の滑らかさ、字ごとの、二つ並べた字の始まりの間の画素の数。一字の形を二つずらして重ねた絵が、二字の絵と同じになる幅を探す。
 */
#include "gdiplus.h"
#include "gdipshow.h"

/* 二つ並べた字の、間の画素の数の上限。 */
#define FARTHEST 40

static DWORD alone[HEIGHT][WIDTH];

/* 一字の絵 `alone` と、それを `apart` 画素ずらした物を重ねた絵が、今の絵か。 */
static BOOL doubled(int top, int bottom, int right, int apart) {
    int x;
    int y;
    for (y = top; y < bottom; y++) {
        for (x = 0; x < right; x++) {
            BOOL lit = alone[y][x] != WHITE || (x >= apart && alone[y][x - apart] != WHITE);
            if ((pixels[y][x] != WHITE) != lit) {
                return FALSE;
            }
        }
    }
    return TRUE;
}

/* 字 `letter` を `times` 個並べた絵。 */
static void letters(U16 letter, int times, GPOBJ font, GPOBJ format, int hint) {
    static const REAL AT[4] = {0x41200000, 0x41200000, 0, 0};
    U16 text[2];
    text[0] = letter;
    text[1] = letter;
    canvas(ARGB, WHITE);
    GdipSetTextRenderingHint(graphics, hint);
    GdipDrawString(graphics, text, times, font, AT, format, black);
}

static void advances(DWORD face, GPOBJ family, GPOBJ format) {
    static const int SIZE[] = {8, 11, 13, 15, 17, 19, 21, 22, 23, 26};
    static const U16 LETTER[] = u"\u3041\u3050\u3056\u305a\u3080\u3092\u30a1\u30a8\u30b2\uff71\uff79\uff7a\uff80";
    DWORD size;
    DWORD letter;
    int hint;
    for (size = 0; size < sizeof SIZE / sizeof SIZE[0]; size++) {
        GPOBJ font = new_font(family, part(SIZE[size], 0));
        for (hint = 1; hint < HINTS; hint += 2) {
            say("kana ");
            say_dec(face);
            say(" ");
            say_dec((DWORD)SIZE[size]);
            say(" ");
            say_dec((DWORD)hint);
            say("=");
            for (letter = 0; LETTER[letter] != 0; letter++) {
                int top = HEIGHT;
                int bottom = 0;
                int apart;
                int x;
                int y;
                letters(LETTER[letter], 1, font, format, hint);
                for (y = 0; y < down; y++) {
                    if (until_drawn(pixels[y], (DWORD)across, WHITE) == across) {
                        continue;
                    }
                    top = y < top ? y : top;
                    bottom = y + 1;
                    for (x = 0; x < across; x++) {
                        alone[y][x] = pixels[y][x];
                    }
                }
                letters(LETTER[letter], 2, font, format, hint);
                for (apart = 1; apart < FARTHEST && !doubled(top, bottom, across, apart); apart++) {
                }
                say(" ");
                say_dec((DWORD)apart);
            }
            end_line();
        }
        GdipDeleteFont(font);
    }
}

void entry(void) {
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    DWORD token = show_start();
    GPOBJ format = new_format(FALSE, 0);
    view(80, 48);
    advances(0, named(u"MS PGothic"), format);
    advances(1, named(u"MS UI Gothic"), format);
    view(WIDTH, HEIGHT);
    GdiplusShutdown(token);
    gp_flush();
    ExitProcess(42);
}
