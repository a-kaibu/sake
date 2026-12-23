/* GdipDrawString の描く行と、長方形の中の置き方。 */
#include "gdiplus.h"
#include "gdipshow.h"

/* 行と、長方形の中の置き方。 */
static void lines(GPOBJ gothic) {
    static const U16 *const TEXT[] = {u"ab\ncde\n\nf", u"ab cd ef", u"\u3042\u3044 \u3046\u3048a", u"a&bc\td"};
    static const REAL RECT[][4] = {
        {0x41200000, 0x41200000, 0, 0}, {0x41200000, 0x41200000, 0x42480000, 0x42480000}, {0x41240000, 0x41240000, 0x42100000, 0x41e40000}, {0x42f00000, 0x42400000, 0, 0},
    };
    static const DWORD FLAGS[] = {0, NO_CLIP, NO_WRAP, NO_WRAP | NO_CLIP, ALWAYS_LAID};
    GPOBJ font = new_font(gothic, part(16, 0));
    DWORD flags;
    DWORD align;
    DWORD text;
    DWORD rect;
    int hint;
    for (rect = 0; rect < 4; rect++) {
        view(rect < 3 ? 96 : WIDTH, rect < 3 ? 88 : HEIGHT);
        for (flags = 0; flags < 5; flags++) {
            for (align = 0; align < 9; align++) {
                GPOBJ format = new_format(FALSE, FLAGS[flags]);
                GdipSetStringFormatAlign(format, align % 3);
                GdipSetStringFormatLineAlign(format, align / 3);
                GdipSetStringFormatHotkeyPrefix(format, 2);
                GdipSetStringFormatTrimming(format, 0);
                for (text = 0; text < 4; text++) {
                    /* アクセス キーの印とタブのある行の折り返しは、行を測るゲストが見る。 */
                    if (text == 3 && rect == 2 && (FLAGS[flags] & NO_WRAP) == 0) {
                        continue;
                    }
                    for (hint = 1; hint < 6; hint += 3) {
                        one("line", flags * 10 + align, text * 10 + rect, TEXT[text], font, RECT[rect], format, hint);
                    }
                }
                GdipDeleteStringFormat(format);
            }
        }
    }
    view(WIDTH, HEIGHT);
    GdipDeleteFont(font);
}

void entry(void) {
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    DWORD token = show_start();
    lines(named(u"MS Gothic"));
    GdiplusShutdown(token);
    gp_flush();
    ExitProcess(42);
}
