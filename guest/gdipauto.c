/*
 * 文字の滑らかさの既定 (TextRenderingHint の 0) の意味。
 *
 * GDI+ は、起動してから初めて置く文章の滑らかさが既定のときだけ画面の設定を読み、終わるまで覚える。初めの文章に
 * 滑らかさの指定があれば、既定は終わるまで白黒 (1) になる。画面の設定は機械で違うので、設定を読んで答えと比べる。
 */
#include "gdiplus.h"
#include "gdipshow.h"

IMPORT int WINAPI GetSystemMetrics(int index);
IMPORT BOOL WINAPI SystemParametersInfoA(UINT action, UINT param, void *value, UINT flags);

static const REAL AT[4] = {0x41200000, 0x41200000, 0, 0};
static GPOBJ font, plain;

/* 滑らかさ `hint` の `text` を、`measured` なら測り、他は描く。 */
static void show(const U16 *text, int hint, BOOL measured) {
    canvas(ARGB, WHITE);
    GdipSetTextRenderingHint(graphics, hint);
    if (measured) {
        REAL bounds[4];
        int fitted;
        int lines;
        GdipMeasureString(graphics, text, -1, font, AT, plain, bounds, &fitted, &lines);
    } else {
        GdipDrawString(graphics, text, -1, font, AT, plain, black);
    }
}

/* 既定の滑らかさの字と、`hint` の字の画素が同じか。 */
static BOOL agrees(int hint) {
    static DWORD held[HEIGHT][WIDTH];
    BOOL same = TRUE;
    int x;
    int y;
    show(u"Ag\u6f22", 0, FALSE);
    for (y = 0; y < down; y++) {
        for (x = 0; x < across; x++) {
            held[y][x] = pixels[y][x];
        }
    }
    show(u"Ag\u6f22", hint, FALSE);
    for (y = 0; y < down; y++) {
        for (x = 0; x < across; x++) {
            same = same && held[y][x] == pixels[y][x];
        }
    }
    return same;
}

/* 画面の設定の滑らかさ: 滑らかにしない、標準、ClearType。 */
static int configured(void) {
    DWORD smooth = 0;
    DWORD kind = 0;
    GetSystemMetrics(0);
    SystemParametersInfoA(0x4a, 0, &smooth, 0);
    SystemParametersInfoA(0x200a, 0, &kind, 0);
    return smooth == 0 ? 1 : kind == 2 ? 5 : 3;
}

void entry(void) {
    static const U16 *const TEXT[] = {u"a", u" ", u""};
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    DWORD token = show_start();
    int system = configured();
    DWORD text;
    int hint;
    int measured;
    view(64, 40);
    for (text = 0; text < 3; text++) {
        for (hint = 0; hint < HINTS; hint++) {
            for (measured = 0; measured < 2; measured++) {
                font = new_font(named(u"MS PGothic"), part(24, 0));
                plain = new_format(FALSE, 0);
                show(TEXT[text], hint, measured != 0);
                say("first ");
                say_dec(text);
                say(" ");
                say_dec((DWORD)hint);
                say(measured != 0 ? " measured=" : " drawn=");
                /* 空の文章は数えないので、次の既定の文章が初めになる。 */
                say_dec((DWORD)agrees(hint == 0 || text == 2 ? system : 1));
                end_line();
                GdiplusShutdown(token);
                token = gp_start();
                GdipCreateSolidFill(BLACK, &black);
                graphics = NULL;
                shown = 0;
            }
        }
    }
    GdiplusShutdown(token);
    gp_flush();
    ExitProcess(42);
}
