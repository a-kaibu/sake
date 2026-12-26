/*
 * Direct3D 5・6 の装置のクリップの状態と統計が、描くとどう変わるか。
 */
#include "d3d6pix.h"

int _fltused = 0;

static const struct placed INSIDE[4] = {
    {{2.0f, 3.0f, 0.25f, 1.0f}, 0xff204080u, 0xff000000u, {0.0f, 0.0f}},
    {{9.0f, 3.0f, 0.5f, 1.0f}, 0xffe01040u, 0xff000000u, {1.0f, 0.0f}},
    {{2.0f, 7.0f, 0.75f, 1.0f}, 0xff10c0f0u, 0xff000000u, {0.0f, 1.0f}},
    {{9.0f, 7.0f, 1.0f, 1.0f}, 0xfff0f020u, 0xff000000u, {1.0f, 1.0f}},
};
/* 描画先の外へはみ出す三角形、全部外の三角形、面積の無い三角形、裏向きの三角形。 */
static const struct placed ODD[12] = {
    {{-4.5f, -2.25f, 0.5f, 1.0f}, 0xff808080u, 0, {0, 0}}, {{20.5f, 5.0f, 0.5f, 1.0f}, 0xff808080u, 0, {0, 0}}, {{3.0f, 19.75f, 0.5f, 1.0f}, 0xff808080u, 0, {0, 0}},
    {{20.0f, 2.0f, 0.5f, 1.0f}, 0xff808080u, 0, {0, 0}}, {{28.0f, 2.0f, 0.5f, 1.0f}, 0xff808080u, 0, {0, 0}}, {{20.0f, 9.0f, 0.5f, 1.0f}, 0xff808080u, 0, {0, 0}},
    {{4.0f, 4.0f, 0.5f, 1.0f}, 0xff808080u, 0, {0, 0}}, {{8.0f, 8.0f, 0.5f, 1.0f}, 0xff808080u, 0, {0, 0}}, {{12.0f, 12.0f, 0.5f, 1.0f}, 0xff808080u, 0, {0, 0}},
    {{2.0f, 2.0f, 0.5f, 1.0f}, 0xff808080u, 0, {0, 0}}, {{2.0f, 9.0f, 0.5f, 1.0f}, 0xff808080u, 0, {0, 0}}, {{9.0f, 2.0f, 0.5f, 1.0f}, 0xff808080u, 0, {0, 0}},
};
/* 変換の要る頂点。右へはみ出すもの、手前へはみ出すもの、全部上に外れたもの。 */
static const struct colored MOVED[9] = {
    {{-0.5f, -0.5f, 0.5f}, 0, 0xff808080u, 0, {0, 0}}, {{1.5f, -0.25f, 0.5f}, 0, 0xff808080u, 0, {0, 0}}, {{-0.25f, 0.5f, 0.5f}, 0, 0xff808080u, 0, {0, 0}},
    {{-0.5f, -0.5f, -0.5f}, 0, 0xff808080u, 0, {0, 0}}, {{0.5f, -0.25f, 0.5f}, 0, 0xff808080u, 0, {0, 0}}, {{-0.25f, 0.5f, 0.5f}, 0, 0xff808080u, 0, {0, 0}},
    {{-0.5f, 2.0f, 0.5f}, 0, 0xff808080u, 0, {0, 0}}, {{0.5f, 2.0f, 0.5f}, 0, 0xff808080u, 0, {0, 0}}, {{0.0f, 3.0f, 0.5f}, 0, 0xff808080u, 0, {0, 0}},
};
static DWORD placed_form;
static DWORD moved_form;

static void counted(void) {
    DWORD got[8];
    DWORD counts[6];
    DWORD i;
    for (i = 0; i < 8; i++) {
        got[i] = 0x5a5a5a5au;
    }
    say("clip", DEVICE(get_clip_status)(device, got));
    words(got, 6);
    for (i = 0; i < 6; i++) {
        counts[i] = 0x5a5a5a5au;
    }
    counts[0] = 24;
    say("stats", DEVICE(get_stats)(device, counts));
    words(counts, 6);
    put("\r\n");
}

/* クリップの状態を、何も描いていないときの値に戻す。 */
static void forget(void) {
    DWORD given[8] = {3, 0x01fff000u, 0, 0, 0, 0, 0, 0};
    given[2] = given[4] = bits_of(2048.0f);
    DEVICE(set_clip_status)(device, given);
}

static void drawn(const char *name, DWORD kind, DWORD form, const void *vertices, DWORD count, DWORD flags) {
    DEVICE(begin_scene)(device);
    say(name, DEVICE(draw_primitive)(device, kind, form, vertices, count, flags));
    DEVICE(end_scene)(device);
    put("\r\n");
    counted();
}

/* 縁の上の点と、端数の位置。 */
static void edges(void) {
    static const float AT[][2] = {{0.0f, 0.0f}, {15.0f, 15.0f}, {16.0f, 16.0f}, {16.25f, 4.0f}, {4.0f, 16.25f}, {-0.25f, 4.0f}, {4.0f, -0.25f}};
    static const float FAR[3] = {-0.25f, 1.0f, 1.25f};
    static const float SHIFT[6] = {0.03125f, 0.0625f, 0.1f, -0.03125f, -0.1f, 0.0f};
    struct placed one[3];
    struct colored turned[3];
    DWORD i;
    DWORD k;
    for (i = 0; i < sizeof AT / sizeof AT[0]; i++) {
        for (k = 0; k < 3; k++) {
            one[k] = INSIDE[0];
            one[k].at[0] = AT[i][0];
            one[k].at[1] = AT[i][1];
        }
        word("at", i);
        forget();
        drawn("edge", 1, placed_form, one, 1, 0);
    }
    for (i = 0; i < 3; i++) {
        for (k = 0; k < 3; k++) {
            one[k] = INSIDE[k];
            one[k].at[2] = FAR[i];
        }
        word("z", i);
        forget();
        drawn("depth", 4, placed_form, one, 3, 0);
    }
    for (i = 0; i < 6; i++) {
        for (k = 0; k < 3; k++) {
            turned[k] = MOVED[k + 3];
            turned[k].at[2] = 0.5f;
            turned[k].at[0] += SHIFT[i];
            turned[k].at[1] += SHIFT[i];
        }
        word("shift", i);
        forget();
        drawn("moved", 4, moved_form, turned, 3, 0);
        forget();
        drawn("point", 1, moved_form, turned, 1, 0);
        forget();
        drawn("unclipped", 4, moved_form, turned, 3, 4);
    }
}

/* 変換の要る頂点の、縁の上と奥行き、画面を覆う三角形、狭いビューポート。 */
static void borders(void) {
    static const float AT[][3] = {{1.0f, 0.0f, 0.5f}, {-1.0f, 0.0f, 0.5f}, {0.0f, 1.0f, 0.5f}, {0.0f, -1.0f, 0.5f}, {0.9375f, -0.9375f, 0.5f}, {0.0f, 0.0f, 0.0f}, {0.0f, 0.0f, 1.0f}, {0.0f, 0.0f, 1.25f}, {0.0f, 0.0f, -0.25f}, {1.25f, 0.0f, 0.5f}};
    static const float COVER[3][3] = {{-3.0f, -3.0f, 0.5f}, {3.0f, -3.0f, 0.5f}, {0.0f, 4.0f, 0.5f}};
    static const float DEEP[3][3] = {{-0.5f, -0.5f, 0.5f}, {0.5f, -0.25f, 1.5f}, {-0.25f, 0.5f, 0.5f}};
    static const DWORD NARROW[11] = {44, 2, 1, 8, 6, 0xbf800000u, 0x3f800000u, 0x40000000u, 0x40000000u, 0, 0x3f800000u};
    static const DWORD WHOLE[11] = {44, 0, 0, SIDE, SIDE, 0xbf800000u, 0x3f800000u, 0x40000000u, 0x40000000u, 0, 0x3f800000u};
    struct colored turned[3];
    struct placed one[3];
    DWORD i;
    DWORD k;
    for (i = 0; i < sizeof AT / sizeof AT[0]; i++) {
        turned[0] = MOVED[0];
        turned[0].at[0] = AT[i][0];
        turned[0].at[1] = AT[i][1];
        turned[0].at[2] = AT[i][2];
        word("border", i);
        forget();
        drawn("point", 1, moved_form, turned, 1, 0);
    }
    for (k = 0; k < 3; k++) {
        turned[k] = MOVED[0];
        turned[k].at[0] = COVER[k][0];
        turned[k].at[1] = COVER[k][1];
        turned[k].at[2] = COVER[k][2];
    }
    forget();
    drawn("cover", 4, moved_form, turned, 3, 0);
    for (k = 0; k < 3; k++) {
        turned[k].at[0] = DEEP[k][0];
        turned[k].at[1] = DEEP[k][1];
        turned[k].at[2] = DEEP[k][2];
    }
    forget();
    drawn("deep", 4, moved_form, turned, 3, 0);
    forget();
    drawn("line", 2, moved_form, MOVED + 3, 2, 0);
    forget();
    drawn("cutline", 2, moved_form, MOVED, 2, 0);
    VIEW(view, set_viewport2)(view, NARROW);
    forget();
    drawn("narrow cover", 4, moved_form, turned, 3, 0);
    for (k = 0; k < 3; k++) {
        turned[k].at[0] = COVER[k][0];
        turned[k].at[1] = COVER[k][1];
        turned[k].at[2] = COVER[k][2];
    }
    forget();
    drawn("narrow big", 4, moved_form, turned, 3, 0);
    for (i = 0; i < 6; i++) {
        static const float SPOT[6][2] = {{1.0f, 1.0f}, {2.0f, 2.0f}, {9.75f, 3.0f}, {10.0f, 3.0f}, {3.0f, 7.0f}, {3.0f, 6.75f}};
        for (k = 0; k < 3; k++) {
            one[k] = INSIDE[0];
            one[k].at[0] = SPOT[i][0];
            one[k].at[1] = SPOT[i][1];
        }
        word("spot", i);
        forget();
        drawn("narrow", 1, placed_form, one, 1, 0);
    }
    VIEW(view, set_viewport2)(view, WHOLE);
}

/* 旗の立て方ごとの SetClipStatus と、使わない頂点のある索引と、索引の組。 */
static void sets(void) {
    static const WORD INDICES[3] = {0, 1, 2};
    struct placed four[4];
    struct colored turned[4];
    DWORD i;
    DWORD k;
    for (i = 1; i <= 8; i++) {
        DWORD given[8] = {i, 0x00000002u, bits_of(2.0f), bits_of(3.0f), bits_of(4.0f), bits_of(5.0f), bits_of(6.0f), bits_of(7.0f)};
        forget();
        word("flags", i);
        say("set", DEVICE(set_clip_status)(device, given));
        put("\r\n");
        counted();
    }
    for (k = 0; k < 4; k++) {
        four[k] = INSIDE[k];
        turned[k] = MOVED[k + 3];
        turned[k].at[2] = 0.5f;
    }
    four[3].at[0] = 30.0f;
    turned[3].at[0] = 1.5f;
    turned[3].at[1] = -0.75f;
    forget();
    DEVICE(begin_scene)(device);
    say("spare", DEVICE(draw_indexed_primitive)(device, 4, placed_form, four, 4, INDICES, 3, 0));
    DEVICE(end_scene)(device);
    put("\r\n");
    counted();
    forget();
    DEVICE(begin_scene)(device);
    say("spare moved", DEVICE(draw_indexed_primitive)(device, 4, moved_form, turned, 4, INDICES, 3, 0));
    DEVICE(end_scene)(device);
    put("\r\n");
    counted();
    forget();
    DEVICE(begin_scene)(device);
    if (at->number == 2) {
        say("begin", ON(DEVICE2, device, begin_indexed)(device, 4, placed_form, four, 4, 0));
        for (k = 0; k < 3; k++) {
            say("index", ON(DEVICE2, device, index)(device, INDICES[k]));
        }
    } else {
        say("begin", ON(DEVICE3, device, begin_indexed)(device, 4, placed_form, four, 4, 0));
        for (k = 0; k < 3; k++) {
            say("index", ON(DEVICE3, device, index)(device, INDICES[k]));
        }
    }
    say("end", DEVICE(end)(device, 0));
    DEVICE(end_scene)(device);
    put("\r\n");
    counted();
}

static void all(void) {
    static const WORD INDICES[6] = {0, 1, 2, 2, 1, 3};
    DWORD i;
    counted();
    drawn("inside", 4, placed_form, INSIDE, 3, 0);
    drawn("outside", 4, placed_form, ODD + 3, 3, 0);
    drawn("inside", 4, placed_form, INSIDE, 3, 0);
    forget();
    drawn("outside", 4, placed_form, ODD + 3, 3, 0);
    forget();
    drawn("past", 4, placed_form, ODD, 3, 0);
    forget();
    drawn("flat", 4, placed_form, ODD + 6, 3, 0);
    forget();
    drawn("back", 4, placed_form, ODD + 9, 3, 0);
    DEVICE(set_render_state)(device, 22, 1);
    forget();
    drawn("strip", 5, placed_form, INSIDE, 4, 0);
    forget();
    drawn("fan", 6, placed_form, INSIDE, 4, 0);
    forget();
    drawn("points", 1, placed_form, INSIDE, 3, 0);
    forget();
    drawn("lines", 2, placed_form, INSIDE, 4, 0);
    forget();
    drawn("linestrip", 3, placed_form, INSIDE, 4, 0);
    forget();
    drawn("noextents", 4, placed_form, INSIDE, 3, 8);
    forget();
    drawn("noclip", 4, placed_form, INSIDE, 3, 4);
    forget();
    DEVICE(begin_scene)(device);
    say("indexed", DEVICE(draw_indexed_primitive)(device, 4, placed_form, INSIDE, 4, INDICES, 6, 0));
    DEVICE(end_scene)(device);
    put("\r\n");
    counted();
    forget();
    DEVICE(begin_scene)(device);
    if (at->number == 2) {
        say("begin", ON(DEVICE2, device, begin)(device, 4, placed_form, 0));
        for (i = 0; i < 3; i++) {
            say("vertex", ON(DEVICE2, device, vertex)(device, &INSIDE[i]));
        }
    } else {
        say("begin", ON(DEVICE3, device, begin)(device, 4, placed_form, 0));
        for (i = 0; i < 3; i++) {
            say("vertex", ON(DEVICE3, device, vertex)(device, &INSIDE[i]));
        }
    }
    say("end", DEVICE(end)(device, 0));
    DEVICE(end_scene)(device);
    put("\r\n");
    counted();
    forget();
    drawn("moved", 4, moved_form, MOVED, 3, 0);
    forget();
    drawn("near", 4, moved_form, MOVED + 3, 3, 0);
    forget();
    drawn("above", 4, moved_form, MOVED + 6, 3, 0);
    drawn("moved", 4, moved_form, MOVED, 3, 0);
    say("nothing", DEVICE(draw_primitive)(device, 4, placed_form, INSIDE, 0, 0));
    put("\r\n");
    counted();
    edges();
    borders();
    sets();
}

static void version_of(DWORD version) {
    placed_form = version == 0 ? 3 : 0x1c4;
    moved_form = version == 0 ? 2 : 0x1e2;
    open_version(version, SIDE);
    put(at->name);
    put("\r\n");
    open_view();
    all();
    word("end", release(view));
    close_version();
}

void entry(void) {
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("d3d6count: start\r\n");
    open_all(OLD);
    version_of(0);
    version_of(1);
    end_all();
    put("d3d6count: exit\r\n");
    ExitProcess(42);
}
