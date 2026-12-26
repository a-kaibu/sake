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


/* 表の無いテクスチャの一部を替えたあと。 */
static void bare(void) {
    static BYTE OTHER[16] = {1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16};
    glBindTexture(GL_TEXTURE_2D, 600);
    sub(GL_TEXTURE_2D, 0, 1, GL_RGBA_, 0x1401u, OTHER);
    held("bare_after", GL_TEXTURE_2D, GL_RGBA_, 0x1401u);
    glBindTexture(GL_TEXTURE_2D, 601);
    held("bare_next", GL_TEXTURE_2D, GL_RGBA_, 0x1401u);
}

/* 誤りが二つ以上あるときの順。 */
static void orders(void) {
    static const struct {
        const char *name;
        DWORD target;
        DWORD internal;
        int width;
        DWORD format;
        DWORD type;
    } CASES[] = {
        {"o_target_width", 0x1234u, GL_RGBA_, 3, GL_RGBA_, 0x1401u},
        {"o_internal_width", GL_TEXTURE_2D, 5, 3, GL_RGBA_, 0x1401u},
        {"o_format_width", GL_TEXTURE_2D, GL_RGBA_, 3, 5u, 0x1401u},
        {"o_type_width", GL_TEXTURE_2D, GL_RGBA_, 3, GL_RGBA_, 0x140Au},
        {"o_proxy_width", GL_PROXY_2D, GL_RGBA_, 3, GL_RGBA_, 0x1401u},
        {"o_proxy_big", GL_PROXY_2D, GL_RGBA_, 0x40000000, GL_RGBA_, 0x1401u},
        {"o_proxy_internal", GL_PROXY_2D, 5, 4, GL_RGBA_, 0x1401u},
        {"w1024", GL_TEXTURE_2D, GL_RGBA_, 1024, GL_RGBA_, 0x1401u},
        {"w2048", GL_TEXTURE_2D, GL_RGBA_, 2048, GL_RGBA_, 0x1401u},
        {"w4096", GL_TEXTURE_2D, GL_RGBA_, 4096, GL_RGBA_, 0x1401u},
        {"w65536", GL_TEXTURE_2D, GL_RGBA_, 65536, GL_RGBA_, 0x1401u},
        {"w131072", GL_TEXTURE_2D, GL_RGBA_, 131072, GL_RGBA_, 0x1401u},
    };
    static BYTE many[131072 * 4];
    DWORD i;
    for (i = 0; i < sizeof CASES / sizeof CASES[0]; i++) {
        glBindTexture(GL_TEXTURE_2D, 700 + i);
        table(CASES[i].target, CASES[i].internal, CASES[i].width, CASES[i].format, CASES[i].type, many);
        verdict(CASES[i].name);
        shown(CASES[i].name, CASES[i].target == 0x1234u ? GL_TEXTURE_2D : CASES[i].target);
    }
}

/* 全ての形式と型で入れて読む。 */
static void kinds(void) {
    static const DWORD FORMATS[] = {0x1903u, 0x1904u, 0x1905u, 0x1906u, GL_RGB, GL_RGBA_, 0x190Au, GL_BGR, GL_BGRA, 0x1901u, 0x1902u};
    static const DWORD TYPES[] = {0x1400u, 0x1401u, 0x1402u, 0x1403u, 0x1404u, 0x1405u, 0x1406u};
    static const float FLOATS[16] = {0.1f, 0.9f, -0.5f, 1.5f, 0.3f, 0.7f, 0.0f, 1.0f, 0.55f, 0.45f, 0.2f, 0.8f, 0.01f, 0.99f, 0.6f, 0.4f};
    static BYTE bytes[256];
    DWORD f;
    DWORD t;
    int i;
    glBindTexture(GL_TEXTURE_2D, 800);
    for (f = 0; f < sizeof FORMATS / sizeof FORMATS[0]; f++) {
        for (t = 0; t < sizeof TYPES / sizeof TYPES[0]; t++) {
            table(GL_TEXTURE_2D, GL_RGBA_, 4, GL_RGBA_, 0x1401u, COLORS);
            table(GL_TEXTURE_2D, GL_RGBA_, 4, FORMATS[f], TYPES[t], TYPES[t] == GL_FLOAT_ ? (const void *)FLOATS : (const void *)COLORS);
            line("put_format", FORMATS[f]);
            line("put_type", TYPES[t]);
            verdict("put_kind");
            held("put_kind", GL_TEXTURE_2D, GL_RGBA_, 0x1401u);
            for (i = 0; i < 256; i++) {
                ((volatile BYTE *)bytes)[i] = 0xAB;
            }
            read_back(GL_TEXTURE_2D, FORMATS[f], TYPES[t], bytes);
            verdict("get_kind");
            dump("get_kind", bytes, 32, 2);
        }
    }
}

/* 画素の変え方と並び。 */
static void transfers(void) {
    static const float ramp[] = {1.0f, 0.0f};
    glBindTexture(GL_TEXTURE_2D, 900);
    glPixelMapfv(0xC76u, 2, ramp);
    glPixelMapfv(0xC77u, 2, ramp);
    glPixelMapfv(0xC78u, 2, ramp);
    glPixelMapfv(0xC79u, 2, ramp);
    glPixelTransferi(0xD10u, 1);
    table(GL_TEXTURE_2D, GL_RGBA_, 4, GL_RGBA_, 0x1401u, COLORS);
    glPixelTransferi(0xD10u, 0);
    held("mapped_put", GL_TEXTURE_2D, GL_RGBA_, 0x1401u);
    glPixelTransferi(0xD10u, 1);
    held("mapped_get", GL_TEXTURE_2D, GL_RGBA_, 0x1401u);
    glPixelTransferi(0xD10u, 0);
    glPixelStorei(0xCF4u, 1);
    table(GL_TEXTURE_2D, GL_RGBA_, 4, GL_RGBA_, 0x1401u, COLORS);
    held("skip_put", GL_TEXTURE_2D, GL_RGBA_, 0x1401u);
    glPixelStorei(0xCF4u, 0);
    glPixelStorei(0xD04u, 1);
    held("skip_get", GL_TEXTURE_2D, GL_RGBA_, 0x1401u);
    glPixelStorei(0xD04u, 0);
    glPixelStorei(0xCF3u, 1);
    table(GL_TEXTURE_2D, GL_RGBA_, 4, GL_RGBA_, 0x1401u, COLORS);
    held("skip_rows_put", GL_TEXTURE_2D, GL_RGBA_, 0x1401u);
    glPixelStorei(0xCF3u, 0);
}

/* 表示リストは、作るときの表の中身を持つか。 */
static void lists(void) {
    static BYTE moving[16] = {1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16};
    int value = 0;
    glBindTexture(GL_TEXTURE_2D, 1000);
    glNewList(2, 0x1300u);
    table(GL_TEXTURE_2D, GL_RGBA_, 4, GL_RGBA_, 0x1401u, moving);
    sub(GL_TEXTURE_2D, 1, 1, GL_RGBA_, 0x1401u, moving);
    glEndList();
    moving[0] = 200;
    glCallList(2);
    held("list_kept", GL_TEXTURE_2D, GL_RGBA_, 0x1401u);
    glNewList(3, 0x1301u);
    ask(GL_TEXTURE_2D, 0x80D9u, &value);
    line("list_asked", (DWORD)value);
    held("list_read", GL_TEXTURE_2D, GL_RGBA_, 0x1401u);
    glEndList();
    glNewList(4, 0x1300u);
    table(GL_PROXY_2D, GL_RGBA_, 8, GL_RGBA_, 0x1401u, moving);
    glEndList();
    shown("list_proxy", GL_PROXY_2D);
    glBegin(4);
    held("within_read", GL_TEXTURE_2D, GL_RGBA_, 0x1401u);
    ask(GL_TEXTURE_2D, 0x80D9u, &value);
    sub(GL_TEXTURE_2D, 0, 1, GL_RGBA_, 0x1401u, moving);
    glEnd();
    verdict("within_read");
    glPushAttrib(0x40000u);
    table(GL_TEXTURE_2D, GL_RGBA_, 1, GL_RGBA_, 0x1401u, moving);
    glPopAttrib();
    held("popped", GL_TEXTURE_2D, GL_RGBA_, 0x1401u);
}


/* まだ何も置いていない確かめるだけの先と、二つ以上の誤り。 */
static void first(void) {
    shown("first_1d", GL_PROXY_1D);
    shown("first_2d", GL_PROXY_2D);
    table(GL_PROXY_2D, GL_RGBA_, 4, 5u, 0x1401u, 0);
    verdict("proxy_format");
    table(GL_PROXY_2D, GL_RGB, 8, GL_RGBA_, 0x140Au, 0);
    verdict("proxy_type");
    shown("proxy_bad", GL_PROXY_2D);
}

static void crossed(void) {
    static const struct {
        const char *name;
        DWORD target;
        int start;
        int count;
        DWORD format;
    } CASES[] = {
        {"x_past_format", GL_TEXTURE_2D, 3, 2, 5u},
        {"x_past_target", 0x1234u, 3, 2, GL_RGBA_},
        {"x_past_proxy", GL_PROXY_2D, 3, 2, GL_RGBA_},
        {"x_negative_format", GL_TEXTURE_2D, 0, -1, 5u},
        {"x_count_big", GL_TEXTURE_2D, 0, 5, GL_RGBA_},
        {"x_count_huge", GL_TEXTURE_2D, 1, 0x7fffffff, GL_RGBA_},
        {"x_one_d", GL_TEXTURE_1D, 0, 1, GL_RGBA_},
    };
    DWORD i;
    for (i = 0; i < sizeof CASES / sizeof CASES[0]; i++) {
        glBindTexture(GL_TEXTURE_2D, 1100 + i);
        table(GL_TEXTURE_2D, GL_RGBA_, 4, GL_RGBA_, 0x1401u, COLORS);
        sub(CASES[i].target, CASES[i].start, CASES[i].count, CASES[i].format, 0x1401u, COLORS + 100);
        verdict(CASES[i].name);
    }
    /* 名前を引く順。 */
    ask(0x1234u, 0x1234u, 0);
    verdict("x_ask");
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
    first();
    tables();
    parts();
    reads();
    states();
    bare();
    orders();
    kinds();
    transfers();
    lists();
    crossed();
    put("glcoltab: exit\r\n");
    ExitProcess(42);
}
