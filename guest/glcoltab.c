/*
 * GL_EXT_paletted_texture の色の表の答え (wglGetProcAddress の返す関数): 表を置く・一部を替える・読み戻す・大きさと形式を聞く。
 */
#include "glbits.h"
#include "wgl.h"

IMPORT void *WINAPI wglGetProcAddress(const char *name);

typedef void(WINAPI *TableFn)(DWORD target, DWORD internal, int width, DWORD format, DWORD type, const void *table);
typedef void(WINAPI *SubFn)(DWORD target, int start, int count, DWORD format, DWORD type, const void *data);
typedef void(WINAPI *ReadFn)(DWORD target, DWORD format, DWORD type, void *out);
typedef void(WINAPI *IntFn)(DWORD target, DWORD name, int *out);
typedef void(WINAPI *FloatFn)(DWORD target, DWORD name, float *out);

#define GL_TEXTURE_1D 0xDE0u
#define GL_TEXTURE_2D 0xDE1u
#define GL_PROXY_1D 0x8063u
#define GL_PROXY_2D 0x8064u
#define GL_RGB 0x1907u
#define GL_RGBA_ 0x1908u
#define GL_BGR 0x80E0u
#define GL_BGRA 0x80E1u
#define GL_INDEX8 0x80E5u
#define GL_UNSIGNED_SHORT_ 0x1403u
#define GL_FLOAT_ 0x1406u

static TableFn table;
static SubFn sub;
static ReadFn read_back;
static IntFn ask;
static FloatFn ask_float;

static BYTE COLORS[8192];

static void verdict(const char *name) {
    line(name, glGetError());
}

/* 表の大きさと形式の八つの値。書かれなければ 0x5A5A5A5A のまま。 */
static void shown(const char *name, DWORD target) {
    DWORD pname;
    int i;
    for (pname = 0x80D8u; pname <= 0x80DFu; pname++) {
        int value = 0x5A5A5A5A;
        ask(target, pname, &value);
        put(name);
        put(" ");
        put_hex(pname);
        put(" ");
        put_hex((DWORD)value);
        put(" ");
        put_hex(glGetError());
        put("\r\n");
    }
    for (i = 0; i < 1; i++) {
        union {
            float f;
            DWORD d;
        } value;
        value.d = 0x5A5A5A5A;
        ask_float(target, 0x80D9u, &value.f);
        line(name, value.d);
        verdict(name);
    }
}

/* 表を読み戻した先頭の 32 バイト。 */
static void held(const char *name, DWORD target, DWORD format, DWORD type) {
    static BYTE bytes[4096];
    int i;
    for (i = 0; i < 4096; i++) {
        ((volatile BYTE *)bytes)[i] = 0xAB;
    }
    read_back(target, format, type, bytes);
    verdict(name);
    dump(name, bytes, 32, 1);
}

static void tables(void) {
    static const struct {
        const char *name;
        DWORD target;
        DWORD internal;
        int width;
        DWORD format;
        DWORD type;
    } CASES[] = {
        {"rgba", GL_TEXTURE_2D, GL_RGBA_, 4, GL_RGBA_, 0x1401u},
        {"rgb", GL_TEXTURE_2D, GL_RGB, 4, GL_RGBA_, 0x1401u},
        {"three", GL_TEXTURE_2D, 3, 4, GL_RGB, 0x1401u},
        {"four", GL_TEXTURE_2D, 4, 4, GL_BGRA, 0x1401u},
        {"rgb5", GL_TEXTURE_2D, 0x8050u, 4, GL_BGR, 0x1401u},
        {"rgba4", GL_TEXTURE_2D, 0x8056u, 4, GL_RGBA_, 0x1401u},
        {"luminance", GL_TEXTURE_2D, 0x1909u, 4, GL_RGBA_, 0x1401u},
        {"alpha", GL_TEXTURE_2D, 0x1906u, 4, GL_RGBA_, 0x1401u},
        {"intensity", GL_TEXTURE_2D, 0x8049u, 4, GL_RGBA_, 0x1401u},
        {"one", GL_TEXTURE_2D, 1, 4, GL_RGBA_, 0x1401u},
        {"index_internal", GL_TEXTURE_2D, GL_INDEX8, 4, GL_RGBA_, 0x1401u},
        {"bad_internal", GL_TEXTURE_2D, 5, 4, GL_RGBA_, 0x1401u},
        {"width0", GL_TEXTURE_2D, GL_RGBA_, 0, GL_RGBA_, 0x1401u},
        {"width1", GL_TEXTURE_2D, GL_RGBA_, 1, GL_RGBA_, 0x1401u},
        {"width3", GL_TEXTURE_2D, GL_RGBA_, 3, GL_RGBA_, 0x1401u},
        {"width256", GL_TEXTURE_2D, GL_RGBA_, 256, GL_RGBA_, 0x1401u},
        {"width512", GL_TEXTURE_2D, GL_RGBA_, 512, GL_RGBA_, 0x1401u},
        {"width_negative", GL_TEXTURE_2D, GL_RGBA_, -1, GL_RGBA_, 0x1401u},
        {"format_index", GL_TEXTURE_2D, GL_RGBA_, 4, 0x1900u, 0x1401u},
        {"format_red", GL_TEXTURE_2D, GL_RGBA_, 4, 0x1903u, 0x1401u},
        {"format_luminance", GL_TEXTURE_2D, GL_RGBA_, 4, 0x1909u, 0x1401u},
        {"format_bad", GL_TEXTURE_2D, GL_RGBA_, 4, 5u, 0x1401u},
        {"type_bad", GL_TEXTURE_2D, GL_RGBA_, 4, GL_RGBA_, 0x140Au},
        {"type_bitmap", GL_TEXTURE_2D, GL_RGBA_, 4, GL_RGBA_, 0x1A00u},
        {"type_short", GL_TEXTURE_2D, GL_RGBA_, 4, GL_RGBA_, GL_UNSIGNED_SHORT_},
        {"target_bad", 0x1234u, GL_RGBA_, 4, GL_RGBA_, 0x1401u},
        {"line", GL_TEXTURE_1D, GL_RGBA_, 8, GL_RGBA_, 0x1401u},
        {"proxy_1d", GL_PROXY_1D, GL_RGBA_, 8, GL_RGBA_, 0x1401u},
        {"proxy_2d", GL_PROXY_2D, GL_RGBA_, 16, GL_RGBA_, 0x1401u},
    };
    DWORD i;
    for (i = 0; i < sizeof CASES / sizeof CASES[0]; i++) {
        /* 前の表を消せないので、場合ごとに新しいテクスチャにする。 */
        DWORD name = 100 + i;
        glBindTexture(CASES[i].target == GL_TEXTURE_1D ? GL_TEXTURE_1D : GL_TEXTURE_2D, name);
        table(CASES[i].target, CASES[i].internal, CASES[i].width, CASES[i].format, CASES[i].type, COLORS);
        verdict(CASES[i].name);
        shown(CASES[i].name, CASES[i].target);
        if (CASES[i].target == GL_TEXTURE_2D) {
            held(CASES[i].name, GL_TEXTURE_2D, GL_RGBA_, 0x1401u);
        }
    }
}

static void parts(void) {
    static const struct {
        const char *name;
        DWORD target;
        int start;
        int count;
        DWORD format;
        DWORD type;
    } CASES[] = {
        {"sub", GL_TEXTURE_2D, 1, 2, GL_RGBA_, 0x1401u},
        {"sub_bgr", GL_TEXTURE_2D, 2, 1, GL_BGR, 0x1401u},
        {"sub_zero", GL_TEXTURE_2D, 0, 0, GL_RGBA_, 0x1401u},
        {"sub_past", GL_TEXTURE_2D, 3, 2, GL_RGBA_, 0x1401u},
        {"sub_start_past", GL_TEXTURE_2D, 4, 0, GL_RGBA_, 0x1401u},
        {"sub_negative_start", GL_TEXTURE_2D, -1, 1, GL_RGBA_, 0x1401u},
        {"sub_negative_count", GL_TEXTURE_2D, 0, -1, GL_RGBA_, 0x1401u},
        {"sub_format_bad", GL_TEXTURE_2D, 0, 1, 5u, 0x1401u},
        {"sub_type_bad", GL_TEXTURE_2D, 0, 1, GL_RGBA_, 0x140Au},
        {"sub_target_bad", 0x1234u, 0, 1, GL_RGBA_, 0x1401u},
        {"sub_proxy", GL_PROXY_2D, 0, 1, GL_RGBA_, 0x1401u},
    };
    DWORD i;
    static BYTE OTHER[16] = {1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16};
    for (i = 0; i < sizeof CASES / sizeof CASES[0]; i++) {
        glBindTexture(GL_TEXTURE_2D, 200 + i);
        table(GL_TEXTURE_2D, GL_RGBA_, 4, GL_RGBA_, 0x1401u, COLORS);
        sub(CASES[i].target, CASES[i].start, CASES[i].count, CASES[i].format, CASES[i].type, OTHER);
        verdict(CASES[i].name);
        held(CASES[i].name, GL_TEXTURE_2D, GL_RGBA_, 0x1401u);
    }
    /* 表の無いテクスチャ。 */
    glBindTexture(GL_TEXTURE_2D, 300);
    shown("none", GL_TEXTURE_2D);
    held("none", GL_TEXTURE_2D, GL_RGBA_, 0x1401u);
    sub(GL_TEXTURE_2D, 0, 1, GL_RGBA_, 0x1401u, OTHER);
    verdict("none_sub");
}

static void reads(void) {
    static const struct {
        const char *name;
        DWORD target;
        DWORD format;
        DWORD type;
    } CASES[] = {
        {"read_bgra", GL_TEXTURE_2D, GL_BGRA, 0x1401u},
        {"read_rgb", GL_TEXTURE_2D, GL_RGB, 0x1401u},
        {"read_red", GL_TEXTURE_2D, 0x1903u, 0x1401u},
        {"read_luminance", GL_TEXTURE_2D, 0x1909u, 0x1401u},
        {"read_float", GL_TEXTURE_2D, GL_RGBA_, GL_FLOAT_},
        {"read_index", GL_TEXTURE_2D, 0x1900u, 0x1401u},
        {"read_bad_type", GL_TEXTURE_2D, GL_RGBA_, 0x140Au},
        {"read_bad_target", 0x1234u, GL_RGBA_, 0x1401u},
        {"read_proxy", GL_PROXY_2D, GL_RGBA_, 0x1401u},
    };
    DWORD i;
    glBindTexture(GL_TEXTURE_2D, 400);
    table(GL_TEXTURE_2D, GL_RGBA_, 4, GL_RGBA_, 0x1401u, COLORS);
    for (i = 0; i < sizeof CASES / sizeof CASES[0]; i++) {
        held(CASES[i].name, CASES[i].target, CASES[i].format, CASES[i].type);
    }
    glPixelStorei(0xD05u, 1);
    glPixelStorei(0xD02u, 7);
    held("read_row_length", GL_TEXTURE_2D, GL_RGB, 0x1401u);
    glPixelStorei(0xD02u, 0);
    glPixelStorei(0xD05u, 4);
    glPixelTransferf(0xD14u, 0.5f);
    table(GL_TEXTURE_2D, GL_RGBA_, 4, GL_RGBA_, 0x1401u, COLORS);
    held("scaled_put", GL_TEXTURE_2D, GL_RGBA_, 0x1401u);
    glPixelTransferf(0xD14u, 1.0f);
    table(GL_TEXTURE_2D, GL_RGBA_, 4, GL_RGBA_, 0x1401u, COLORS);
    glPixelTransferf(0xD14u, 0.5f);
    held("scaled_get", GL_TEXTURE_2D, GL_RGBA_, 0x1401u);
    glPixelTransferf(0xD14u, 1.0f);
}

static void states(void) {
    glBindTexture(GL_TEXTURE_2D, 500);
    glBegin(4);
    table(GL_TEXTURE_2D, GL_RGBA_, 4, GL_RGBA_, 0x1401u, COLORS);
    glEnd();
    verdict("within");
    shown("within", GL_TEXTURE_2D);
    glNewList(1, 0x1300u);
    table(GL_TEXTURE_2D, GL_RGBA_, 4, GL_RGBA_, 0x1401u, COLORS);
    verdict("compiled");
    glEndList();
    shown("compiled", GL_TEXTURE_2D);
    glCallList(1);
    verdict("called");
    shown("called", GL_TEXTURE_2D);
}

void entry(void) {
    HBITMAP bitmap;
    BYTE *pixels;
    HDC dc;
    HGLRC context;
    int i;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    for (i = 0; i < 8192; i++) {
        COLORS[i] = (BYTE)(i * 37 + 11);
    }
    dc = gl_surface(32, FALSE, 8, 8, &bitmap, &pixels);
    line("format", (DWORD)pick(dc, PFD_DRAW_TO_BITMAP, 32, 0, 0));
    context = wglCreateContext(dc);
    line("current", (DWORD)wglMakeCurrent(dc, context));
    table = (TableFn)wglGetProcAddress("glColorTableEXT");
    sub = (SubFn)wglGetProcAddress("glColorSubTableEXT");
    read_back = (ReadFn)wglGetProcAddress("glGetColorTableEXT");
    ask = (IntFn)wglGetProcAddress("glGetColorTableParameterivEXT");
    ask_float = (FloatFn)wglGetProcAddress("glGetColorTableParameterfvEXT");
    tables();
    parts();
    reads();
    states();
    put("glcoltab: exit\r\n");
    ExitProcess(42);
}
