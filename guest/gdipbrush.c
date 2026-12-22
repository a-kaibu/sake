/*
 * GDI+ の塗りの筆 (GpBrush) のうち、一色の筆と網かけの筆の格子。
 *
 * 色のそのままの読み返し、網かけの形の番号の範囲、写し、種類の違う筆への関数、NULL と正しくない引数を書く。
 */
#include "gdiplus.h"

IMPORT DWORD WINAPI GdipCreateSolidFill(DWORD color, GPOBJ *made);
IMPORT DWORD WINAPI GdipGetSolidFillColor(GPOBJ brush, DWORD *color);
IMPORT DWORD WINAPI GdipSetSolidFillColor(GPOBJ brush, DWORD color);
IMPORT DWORD WINAPI GdipCreateHatchBrush(int style, DWORD fore, DWORD back, GPOBJ *made);
IMPORT DWORD WINAPI GdipGetHatchStyle(GPOBJ brush, int *style);
IMPORT DWORD WINAPI GdipGetHatchForegroundColor(GPOBJ brush, DWORD *color);
IMPORT DWORD WINAPI GdipGetHatchBackgroundColor(GPOBJ brush, DWORD *color);
IMPORT DWORD WINAPI GdipCloneBrush(GPOBJ brush, GPOBJ *made);
IMPORT DWORD WINAPI GdipDeleteBrush(GPOBJ brush);
IMPORT DWORD WINAPI GdipGetBrushType(GPOBJ brush, int *type);

typedef DWORD(WINAPI *GET)(GPOBJ brush, DWORD *value);

static void got(const char *name, GET get, GPOBJ brush) {
    DWORD value = UNSET;
    say(" ");
    say(name);
    say(":");
    say_status(get(brush, &value));
    say_words(&value, 1);
}

/* 種類によらず、全ての読み出しの答え。 */
static void shown(const char *name, GPOBJ brush) {
    say(name);
    say("=");
    got("type", (GET)GdipGetBrushType, brush);
    got("color", GdipGetSolidFillColor, brush);
    got("style", (GET)GdipGetHatchStyle, brush);
    got("fore", GdipGetHatchForegroundColor, brush);
    got("back", GdipGetHatchBackgroundColor, brush);
    end_line();
}

static void solids(void) {
    static const DWORD COLORS[8] = {0, 0xffffffff, 0xff102030, 0x80ff8040, 0x00ffffff, 0x01020304, 0x7f000000, 0xff000000};
    DWORD i;
    for (i = 0; i < 8; i++) {
        GPOBJ brush = NULL;
        GPOBJ other = NULL;
        refused("solid", GdipCreateSolidFill(COLORS[i], &brush));
        shown("solid", brush);
        refused("solid.clone", GdipCloneBrush(brush, &other));
        refused("solid.set", GdipSetSolidFillColor(brush, COLORS[7 - i]));
        shown("solid.set", brush);
        shown("solid.other", other);
        refused("solid.delete", GdipDeleteBrush(brush));
        shown("solid.left", other);
        GdipDeleteBrush(other);
    }
}

static void hatches(void) {
    static const int FAR[4] = {-2147483647 - 1, 2147483647, 256, 0x10000};
    int style;
    for (style = -2; style < 56 + 4; style++) {
        GPOBJ brush = (GPOBJ)UNSET;
        int asked = style < 56 ? style : FAR[style - 56];
        say("hatch ");
        say_hex((DWORD)asked);
        say("=");
        say_status(GdipCreateHatchBrush(asked, 0x80102030u + (DWORD)style, 0x00ff00ffu ^ (DWORD)style, &brush));
        say(brush == NULL ? " null" : (brush == (GPOBJ)UNSET ? " unset" : " made"));
        end_line();
        if (brush != NULL && brush != (GPOBJ)UNSET) {
            GPOBJ other = NULL;
            shown("hatch", brush);
            refused("hatch.set", GdipSetSolidFillColor(brush, 0xff112233));
            shown("hatch.set", brush);
            refused("hatch.clone", GdipCloneBrush(brush, &other));
            refused("hatch.delete", GdipDeleteBrush(brush));
            shown("hatch.other", other);
            GdipDeleteBrush(other);
        }
    }
}

/* NULL の答え。brush は NULL か、起きているときの筆。 */
static void refusals(GPOBJ solid, GPOBJ hatch) {
    GPOBJ made = (GPOBJ)UNSET;
    DWORD value = UNSET;
    refused("solid.null_out", GdipCreateSolidFill(0, NULL));
    refused("hatch.null_out", GdipCreateHatchBrush(0, 0, 0, NULL));
    refused("hatch.wrong_null_out", GdipCreateHatchBrush(-1, 0, 0, NULL));
    refused("clone.null", GdipCloneBrush(NULL, &made));
    refused("made.unset", made == (GPOBJ)UNSET);
    refused("delete.null", GdipDeleteBrush(NULL));
    refused("type.null", GdipGetBrushType(NULL, (int *)&value));
    refused("color.null", GdipGetSolidFillColor(NULL, &value));
    refused("set.null", GdipSetSolidFillColor(NULL, 0));
    refused("style.null", GdipGetHatchStyle(NULL, (int *)&value));
    refused("fore.null", GdipGetHatchForegroundColor(NULL, &value));
    refused("back.null", GdipGetHatchBackgroundColor(NULL, &value));
    refused("value.unset", value == UNSET);
    if (solid != NULL) {
        refused("clone.null_out", GdipCloneBrush(solid, NULL));
        refused("type.null_out", GdipGetBrushType(solid, NULL));
        refused("color.null_out", GdipGetSolidFillColor(solid, NULL));
        refused("style.null_out", GdipGetHatchStyle(hatch, NULL));
        refused("fore.null_out", GdipGetHatchForegroundColor(hatch, NULL));
        refused("back.null_out", GdipGetHatchBackgroundColor(hatch, NULL));
        refused("color.hatch_null_out", GdipGetSolidFillColor(hatch, NULL));
        refused("style.solid_null_out", GdipGetHatchStyle(solid, NULL));
    }
}

static void stopped(const char *when) {
    GPOBJ made = (GPOBJ)UNSET;
    say(when);
    end_line();
    refused("solid", GdipCreateSolidFill(0, &made));
    refused("hatch", GdipCreateHatchBrush(0, 0, 0, &made));
    refused("hatch.wrong", GdipCreateHatchBrush(-1, 0, 0, &made));
    refused("made.unset", made == (GPOBJ)UNSET);
    refusals(NULL, NULL);
}

void entry(void) {
    DWORD token;
    GPOBJ solid = NULL;
    GPOBJ hatch = NULL;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    say("gdipbrush: start\r\n");
    SetLastError(MARK);
    stopped("before_startup");
    token = gp_start();
    solids();
    hatches();
    say("refusals\r\n");
    GdipCreateSolidFill(0xff010203, &solid);
    GdipCreateHatchBrush(7, 0xff010203, 0xff040506, &hatch);
    refusals(solid, hatch);
    GdiplusShutdown(token);
    SetLastError(MARK);
    stopped("after_shutdown");
    say("gdipbrush: end\r\n");
    gp_flush();
    ExitProcess(42);
}
