/*
 * Direct3D 5・6 のソフトウェアの装置で描く画素: ビューポートの切り取る箱、材料と光、背景の材料での消去、頂点を一つずつ渡す描画。
 */
#include "d3d6.h"

int _fltused = 0;

typedef HRESULT(WINAPI *SET)(void *self, DWORD state, DWORD value);
typedef HRESULT(WINAPI *HANDLE_OF)(void *self, DWORD handle);
typedef HRESULT(WINAPI *BEGIN)(void *self, DWORD kind, DWORD form, DWORD flags);

#define SIDE 16
#define EMPTY 0x00123456u

static void *view;
static void *material;
static void *light;

/* 描画先を EMPTY で塗る。 */
static void wipe(void) {
    BYTE *pixels = open_pixels(target);
    DWORD x;
    DWORD y;
    for (y = 0; y < SIDE; y++) {
        for (x = 0; x < SIDE; x++) {
            store(pixels + y * got[4] + x * 4, 4, EMPTY);
        }
    }
    close_pixels(target);
}

/* 描画先の、EMPTY と違う画素。 */
static void dump(void) {
    const BYTE *pixels = open_pixels(target);
    DWORD x;
    DWORD y;
    for (y = 0; y < SIDE; y++) {
        DWORD any = 0;
        for (x = 0; x < SIDE; x++) {
            DWORD value = load(pixels + y * got[4] + x * 4, 4);
            if (value == EMPTY) {
                if (any != 0) {
                    put(".");
                }
                continue;
            }
            if (any == 0) {
                put(" ");
                digits(y);
                put("+");
                digits(x);
                put(":");
                any = 1;
            }
            digits(value >> 24);
            digits(value >> 16 & 0xff);
            digits(value >> 8 & 0xff);
            digits(value & 0xff);
            put(",");
        }
    }
    close_pixels(target);
    put("\r\n");
}

static void drawn(const char *name, DWORD version, DWORD kind, DWORD form, const void *vertices, DWORD count, DWORD flags) {
    static const DWORD FORMS[2][3] = {{1, 2, 3}, {0x112, 0x1e2, 0x1c4}};
    HRESULT hr;
    wipe();
    say(name, ((CALL1)SLOT(device, at->begin))(device));
    hr = ((DRAW)SLOT(device, at->draw))(device, kind, FORMS[version][form], vertices, count, flags);
    word("draw", (DWORD)hr);
    word("end", (DWORD)((CALL1)SLOT(device, at->end))(device));
    dump();
}

/* 面の向きが手前の、三つの角の法線が違う三角形。 */
static const float LIT[3][8] = {{-0.75f, -0.75f, 0.5f, 0.0f, 0.0f, -1.0f, 0.0f, 0.0f}, {-0.75f, 0.875f, 0.25f, 0.6f, 0.0f, -0.8f, 0.0f, 1.0f}, {0.875f, 0.5f, 0.75f, 0.0f, 0.8f, -0.6f, 1.0f, 0.0f}};

struct colored {
    float at[3];
    DWORD zero;
    DWORD color;
    DWORD specular;
    float uv[2];
};

struct placed {
    float at[4];
    DWORD color;
    DWORD specular;
    float uv[2];
};

/* 旧い形 (SetViewport) と新しい形 (SetViewport2) の箱。 */
static void box(DWORD form, DWORD x, DWORD y, DWORD wide, DWORD high, float a, float b, float c, float d, float e, float f) {
    DWORD given[11];
    given[0] = 44;
    given[1] = x;
    given[2] = y;
    given[3] = wide;
    given[4] = high;
    given[5] = bits_of(a);
    given[6] = bits_of(b);
    given[7] = bits_of(c);
    given[8] = bits_of(d);
    given[9] = bits_of(e);
    given[10] = bits_of(f);
    say(form == 0 ? "viewport1" : "viewport2", ((ONE)SLOT(view, form == 0 ? 5 : 17))(view, given));
    put("\r\n");
}

static void shapes(DWORD version) {
    static const struct colored COLORED[3] = {{{-0.75f, -0.75f, 0.5f}, 0, 0xff204080u, 0xff000000u, {0.0f, 0.0f}}, {{-0.75f, 0.875f, 0.25f}, 0, 0xffe01040u, 0xff000000u, {0.0f, 0.0f}}, {{0.875f, 0.5f, 0.75f}, 0, 0xff10c0f0u, 0xff000000u, {0.0f, 0.0f}}};
    static const struct placed PLACED[3] = {{{2.0f, 1.0f, 0.5f, 1.0f}, 0xff204080u, 0xff000000u, {0.0f, 0.0f}}, {{14.5f, 3.0f, 0.5f, 1.0f}, 0xffe01040u, 0xff000000u, {0.0f, 0.0f}}, {{4.0f, 15.0f, 0.5f, 1.0f}, 0xff10c0f0u, 0xff000000u, {0.0f, 0.0f}}};
    drawn("lit", version, 4, 0, LIT, 3, 0);
    drawn("colored", version, 4, 1, COLORED, 3, 0);
    drawn("placed", version, 4, 2, PLACED, 3, 0);
    drawn("placed/noclip", version, 4, 2, PLACED, 3, 4);
}

static void light_kind(DWORD version, DWORD kind, DWORD size, DWORD flags) {
    DWORD given[20];
    DWORD i;
    for (i = 0; i < 20; i++) {
        given[i] = 0;
    }
    given[0] = size;
    given[1] = kind;
    given[2] = bits_of(0.875f);
    given[3] = bits_of(0.625f);
    given[4] = bits_of(0.375f);
    given[6] = bits_of(0.25f);
    given[7] = bits_of(0.5f);
    given[8] = bits_of(-1.5f);
    given[9] = bits_of(-0.25f);
    given[10] = bits_of(-0.25f);
    given[11] = bits_of(1.0f);
    given[12] = bits_of(10.0f);
    given[13] = bits_of(1.0f);
    given[14] = bits_of(0.5f);
    given[15] = bits_of(0.25f);
    given[16] = bits_of(0.125f);
    given[17] = bits_of(0.5f);
    given[18] = bits_of(1.0f);
    given[19] = flags;
    say("light", ((ONE)SLOT(light, 4))(light, given));
    word("kind", kind);
    word("size", size);
    word("flags", flags);
    put("\r\n");
    drawn("lit", version, 4, 0, LIT, 3, 0);
}

static void clears(DWORD version) {
    static const LONG RECTS[2][4] = {{2, 3, 7, 9}, {6, 1, 20, 5}};
    static const DWORD FLAGS[3] = {1, 2, 3};
    DWORD i;
    for (i = 0; i < 3; i++) {
        wipe();
        say("clear", ((CLEAR)SLOT(view, 12))(view, 2, RECTS[0], FLAGS[i]));
        word("flags", FLAGS[i]);
        dump();
    }
    wipe();
    say("clear/none", ((CLEAR)SLOT(view, 12))(view, 0, NULL, 1));
    dump();
    if (version == 1) {
        for (i = 0; i < 3; i++) {
            wipe();
            say("clear2", ((CLEAR2)SLOT(view, 20))(view, 2, RECTS[0], FLAGS[i], 0x80a0b0c0u, 0.5f, 0));
            word("flags", FLAGS[i]);
            dump();
        }
        wipe();
        say("clear2/none", ((CLEAR2)SLOT(view, 20))(view, 0, NULL, 1, 0x80a0b0c0u, 0.5f, 0));
        dump();
    }
}

/* 頂点を一つずつ渡す描画 (Begin・Vertex・End)。 */
static void one_by_one(DWORD version) {
    static const DWORD FORMS[2] = {1, 0x112};
    DWORD begin = version == 0 ? 17 : 16;
    DWORD i;
    wipe();
    say("scene", ((CALL1)SLOT(device, at->begin))(device));
    word("begin", (DWORD)((BEGIN)SLOT(device, begin))(device, 4, FORMS[version], 0));
    for (i = 0; i < 3; i++) {
        word("vertex", (DWORD)((ONE)SLOT(device, begin + 2))(device, (void *)LIT[i]));
    }
    word("done", (DWORD)((HANDLE_OF)SLOT(device, begin + 4))(device, 0));
    word("end", (DWORD)((CALL1)SLOT(device, at->end))(device));
    dump();
}

static void version_of(DWORD version) {
    DWORD given[20];
    DWORD handle = 0;
    DWORD i;
    open_version(version, SIDE);
    put(at->name);
    put("\r\n");
    ((SET)SLOT(device, at->set_state))(device, 22, 1);
    ((CALL4)SLOT(root3d, 6))(root3d, &view, NULL, NULL);
    ((CALL4)SLOT(root3d, 5))(root3d, &material, NULL, NULL);
    ((CALL4)SLOT(root3d, 4))(root3d, &light, NULL, NULL);
    drawn("no viewport", version, 4, 0, LIT, 3, 0);
    ((ONE)SLOT(device, at->add))(device, view);
    drawn("not current", version, 4, 0, LIT, 3, 0);
    say("unset", ((ONE)SLOT(device, at->set_current))(device, view));
    put("\r\n");
    drawn("no box", version, 4, 0, LIT, 3, 0);
    box(1, 0, 0, SIDE, SIDE, -1.0f, 1.0f, 2.0f, 2.0f, 0.0f, 1.0f);
    say("current", ((ONE)SLOT(device, at->set_current))(device, view));
    put("\r\n");
    clears(version);
    drawn("no material", version, 4, 0, LIT, 3, 0);
    for (i = 0; i < 20; i++) {
        given[i] = 0;
    }
    given[0] = 80;
    given[1] = bits_of(0.75f);
    given[2] = bits_of(0.5f);
    given[3] = bits_of(1.0f);
    given[4] = bits_of(1.0f);
    given[5] = bits_of(0.5f);
    given[6] = bits_of(1.0f);
    given[7] = bits_of(0.25f);
    given[9] = bits_of(0.5f);
    given[10] = bits_of(0.75f);
    given[11] = bits_of(0.25f);
    given[13] = bits_of(0.0625f);
    given[14] = bits_of(0.125f);
    given[15] = bits_of(0.0f);
    given[17] = bits_of(8.0f);
    given[19] = 1;
    ((ONE)SLOT(material, 3))(material, given);
    ((CALL3)SLOT(material, 5))(material, device, &handle);
    say("background", ((HANDLE_OF)SLOT(view, 8))(view, handle));
    put("\r\n");
    clears(version);
    say("material", ((SET)SLOT(device, at->set_light))(device, 1, handle));
    say("ambient", ((SET)SLOT(device, at->set_light))(device, 2, 0xff404040u));
    put("\r\n");
    shapes(version);
    ((ONE)SLOT(view, 13))(view, light);
    drawn("light unset", version, 4, 0, LIT, 3, 0);
    light_kind(version, 1, 76, 0);
    light_kind(version, 1, 80, 3);
    light_kind(version, 1, 80, 1);
    light_kind(version, 1, 80, 0);
    light_kind(version, 2, 80, 1);
    light_kind(version, 3, 80, 1);
    light_kind(version, 3, 80, 3);
    ((SET)SLOT(device, at->set_state))(device, 29, 0);
    drawn("no specular", version, 4, 0, LIT, 3, 0);
    ((SET)SLOT(device, at->set_state))(device, 29, 1);
    drawn("specular", version, 4, 0, LIT, 3, 0);
    drawn("unlit flag", version, 4, 0, LIT, 3, 8);
    one_by_one(version);
    box(1, 3, 2, 10, 12, -0.5f, 0.75f, 1.0f, 1.5f, 0.25f, 0.75f);
    shapes(version);
    box(0, 3, 2, 10, 12, 4.0f, 5.0f, 1.0f, 1.0f, 0.0f, 1.0f);
    shapes(version);
    clears(version);
    word("end", release(view));
    word("end", release(light));
    word("end", release(material));
    close_version();
}

void entry(void) {
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("d3d6draw: start\r\n");
    open_all(OLD);
    version_of(0);
    version_of(1);
    end_all();
    put("d3d6draw: exit\r\n");
    ExitProcess(42);
}
