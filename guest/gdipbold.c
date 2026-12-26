/* 自作書体の四角・斜辺・丸・細い縦線と横線を、同じ原点で普通の太さと合成太字で描く。 */
#include "gdiplus.h"
#include "gdipshow.h"
#include "drawfont.h"

/* 白以外を含む行ごとに、行、最初の列、最後の列までの ARGB を書く。 */
static void rows(void) {
    int y;
    for (y = 0; y < down; y++) {
        const DWORD *row = pixels[y];
        int left = until_drawn(row, (DWORD)across, WHITE);
        int right = across;
        if (left == across) {
            continue;
        }
        while (row[right - 1] == WHITE) {
            right--;
        }
        say_dec((DWORD)y);
        say(" ");
        say_dec((DWORD)left);
        say_words(row + left, (DWORD)(right - left));
        end_line();
    }
}

void entry(void) {
    static const REAL at[4] = {0x41200000, 0x41200000, 0, 0};
    static const U16 letters[] = u"ABCDE";
    DWORD token;
    GPOBJ family, format;
    int size, style, hint, i;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    say("gdipbold: start");
    end_line();
    token = show_start();
    family = family_of(DRAWFONT, sizeof DRAWFONT);
    format = new_format(TRUE, NO_CLIP | NO_WRAP);
    view(64, 64);
    for (size = 24; size <= 40; size += 16) {
        for (style = 0; style <= 1; style++) {
            GPOBJ font = NULL;
            GdipCreateFont(family, part(size, 0), style, PIXELS, &font);
            for (hint = 3; hint <= 5; hint++) {
                for (i = 0; letters[i]; i++) {
                    U16 glyph[2] = {letters[i], 0};
                    char label[2] = {(char)letters[i], 0};
                    one(label, (DWORD)size, (DWORD)style, glyph, font, at, format, hint);
                    rows();
                }
            }
            GdipDeleteFont(font);
        }
    }
    view(WIDTH, HEIGHT);
    GdipDeleteStringFormat(format);
    GdipDeleteFontFamily(family);
    GdipDeleteBrush(black);
    GdiplusShutdown(token);
    gp_flush();
    ExitProcess(42);
}
