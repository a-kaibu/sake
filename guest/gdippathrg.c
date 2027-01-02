/*
 * GDI+ の道を作る・写す・読む・消す関数と、描く先を使わない領域の関数。
 * 値は全て REAL のビット列か整数。作った物のポインタは出さず、あるかどうかだけを出す。
 */
#include "gdiplus.h"

IMPORT DWORD WINAPI GdipCreatePath(int fill, GPOBJ *made);
IMPORT DWORD WINAPI GdipCreatePath2(const REAL *points, const unsigned char *types, int count, int fill, GPOBJ *made);
IMPORT DWORD WINAPI GdipCreatePath2I(const int *points, const unsigned char *types, int count, int fill, GPOBJ *made);
IMPORT DWORD WINAPI GdipClonePath(GPOBJ path, GPOBJ *made);
IMPORT DWORD WINAPI GdipDeletePath(GPOBJ path);
IMPORT DWORD WINAPI GdipResetPath(GPOBJ path);
IMPORT DWORD WINAPI GdipGetPointCount(GPOBJ path, DWORD *count);
IMPORT DWORD WINAPI GdipGetPathPoints(GPOBJ path, DWORD *points, int count);
IMPORT DWORD WINAPI GdipGetPathTypes(GPOBJ path, unsigned char *types, int count);
IMPORT DWORD WINAPI GdipGetPathFillMode(GPOBJ path, DWORD *fill);
IMPORT DWORD WINAPI GdipSetPathFillMode(GPOBJ path, int fill);
IMPORT DWORD WINAPI GdipCreateRegion(GPOBJ *made);
IMPORT DWORD WINAPI GdipCreateRegionRect(const REAL *rect, GPOBJ *made);
IMPORT DWORD WINAPI GdipCreateRegionRectI(const int *rect, GPOBJ *made);
IMPORT DWORD WINAPI GdipDeleteRegion(GPOBJ region);
IMPORT DWORD WINAPI GdipSetEmpty(GPOBJ region);
IMPORT DWORD WINAPI GdipSetInfinite(GPOBJ region);

/* 結果と、作った物があるか。 */
static void made_as(const char *name, DWORD status, const GPOBJ *made) {
    say(name);
    say("=");
    say_status(status);
    say(*made == (GPOBJ)UNSET ? " unset" : (*made == NULL ? " null" : " made"));
    end_line();
}

static void look(GPOBJ path) {
    DWORD count = UNSET, fill = UNSET, points[8];
    unsigned char types[4] = {0xcc, 0xcc, 0xcc, 0xcc};
    DWORD i;
    for (i = 0; i < 8; i++) points[i] = 0xccccccccu;
    say("look");
    say_status(GdipGetPointCount(path, &count));
    say(" ");
    say_hex(count);
    say_status(GdipGetPathFillMode(path, &fill));
    say(" ");
    say_hex(fill);
    say_status(GdipGetPathPoints(path, points, 4));
    say_words(points, 8);
    say_status(GdipGetPathTypes(path, types, 4));
    for (i = 0; i < 4; i++) {
        say(" ");
        say_hex(types[i]);
    }
    end_line();
    gp_flush();
}

static void paths(void) {
    static const REAL points[6] = {0x3f800000, 0x40000000, 0x40400000, 0x3fc00000, 0x80000000, 0x7fc00000};
    static const int wholes[6] = {1, -2, 3, 2147483647, -2147483647 - 1, 16777217};
    static const unsigned char types[3] = {0, 1, 0x81};
    static const int counts[4] = {3, 0, -1, 2};
    static const int fills[4] = {0, 1, 2, -1};
    int i, f;
    for (f = 0; f < 4; f++) {
        GPOBJ path = (GPOBJ)UNSET;
        made_as("path", GdipCreatePath(fills[f], &path), &path);
        if (path != NULL && path != (GPOBJ)UNSET) {
            look(path);
            refused("fill.set", GdipSetPathFillMode(path, fills[(f + 1) % 4]));
            look(path);
            GdipDeletePath(path);
        }
        for (i = 0; i < 4; i++) {
            GPOBJ listed = (GPOBJ)UNSET, whole = (GPOBJ)UNSET, copy = (GPOBJ)UNSET;
            made_as("listed", GdipCreatePath2(points, types, counts[i], fills[f], &listed), &listed);
            made_as("whole", GdipCreatePath2I(wholes, types, counts[i], fills[f], &whole), &whole);
            if (listed != NULL && listed != (GPOBJ)UNSET) {
                look(listed);
                made_as("copy", GdipClonePath(listed, &copy), &copy);
                refused("reset", GdipResetPath(listed));
                look(listed);
                look(copy);
                GdipDeletePath(copy);
                GdipDeletePath(listed);
            }
            if (whole != NULL && whole != (GPOBJ)UNSET) {
                look(whole);
                GdipDeletePath(whole);
            }
        }
    }
}

static void regions(void) {
    static const REAL rect[4] = {0x3f800000, 0x40000000, 0x40400000, 0x7fc00000};
    static const int wholes[4] = {1, -2, 2147483647, 0};
    GPOBJ made[3];
    int i;
    for (i = 0; i < 3; i++) made[i] = (GPOBJ)UNSET;
    made_as("region", GdipCreateRegion(&made[0]), &made[0]);
    made_as("rect", GdipCreateRegionRect(rect, &made[1]), &made[1]);
    made_as("recti", GdipCreateRegionRectI(wholes, &made[2]), &made[2]);
    for (i = 0; i < 3; i++) {
        refused("empty", GdipSetEmpty(made[i]));
        refused("infinite", GdipSetInfinite(made[i]));
        refused("delete", GdipDeleteRegion(made[i]));
    }
}

static void refusals(void) {
    static const REAL rect[4] = {0, 0, 0, 0};
    static const int wholes[4] = {0, 0, 0, 0};
    static const unsigned char types[1] = {0};
    GPOBJ made = (GPOBJ)UNSET;
    DWORD value = UNSET;
    refused("path.null_out", GdipCreatePath(0, NULL));
    refused("listed.null_points", GdipCreatePath2(NULL, types, 1, 0, &made));
    refused("listed.null_types", GdipCreatePath2(rect, NULL, 1, 0, &made));
    refused("listed.null_out", GdipCreatePath2(rect, types, 1, 0, NULL));
    refused("whole.null_points", GdipCreatePath2I(NULL, types, 1, 0, &made));
    refused("clone.null", GdipClonePath(NULL, &made));
    refused("delete.null", GdipDeletePath(NULL));
    refused("reset.null", GdipResetPath(NULL));
    refused("count.null", GdipGetPointCount(NULL, &value));
    refused("points.null", GdipGetPathPoints(NULL, &value, 1));
    refused("types.null", GdipGetPathTypes(NULL, (unsigned char *)&value, 1));
    refused("fill.null", GdipGetPathFillMode(NULL, &value));
    refused("fill.set.null", GdipSetPathFillMode(NULL, 0));
    refused("region.null_out", GdipCreateRegion(NULL));
    refused("rect.null", GdipCreateRegionRect(NULL, &made));
    refused("rect.null_out", GdipCreateRegionRect(rect, NULL));
    refused("recti.null", GdipCreateRegionRectI(NULL, &made));
    refused("recti.null_out", GdipCreateRegionRectI(wholes, NULL));
    refused("region.delete.null", GdipDeleteRegion(NULL));
    refused("empty.null", GdipSetEmpty(NULL));
    refused("infinite.null", GdipSetInfinite(NULL));
    refused("made.unset", made == (GPOBJ)UNSET);
    refused("value.unset", value == UNSET);
}

static void stopped(const char *when) {
    GPOBJ made = (GPOBJ)UNSET;
    say(when);
    end_line();
    made_as("path", GdipCreatePath(0, &made), &made);
    made_as("region", GdipCreateRegion(&made), &made);
    refusals();
}

void entry(void) {
    DWORD token;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    say("gdippathrg: start\r\n");
    SetLastError(MARK);
    stopped("before_startup");
    token = gp_start();
    paths();
    regions();
    refusals();
    GdiplusShutdown(token);
    SetLastError(MARK);
    stopped("after_shutdown");
    say("gdippathrg: end\r\n");
    gp_flush();
    ExitProcess(42);
}
