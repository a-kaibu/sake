/*
 * GL_EXT_paletted_texture の番号のテクスチャ: 入れる・形式を聞く・読み戻す・色の表を通して描く・表を替える。
 */
#include "glbits.h"
#include "wgl.h"

IMPORT void *WINAPI wglGetProcAddress(const char *name);

typedef void(WINAPI *TableFn)(DWORD target, DWORD internal, int width, DWORD format, DWORD type, const void *table);
typedef void(WINAPI *SubFn)(DWORD target, int start, int count, DWORD format, DWORD type, const void *data);

#define GL_TEXTURE_1D 0xDE0u
#define GL_TEXTURE_2D 0xDE1u
#define GL_PROXY_2D 0x8064u
#define GL_RGB 0x1907u
#define INDEX8 0x80E5u
#define ENV 0x2300u

static TableFn table;
static SubFn sub;

/* 四つの番号の色。 */
static const BYTE COLORS[16] = {255, 0, 0, 255, 0, 255, 0, 192, 0, 0, 255, 128, 250, 240, 10, 64};
static BYTE source[64] = {0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 16, 255, 128, 127, 3, 2};
static const unsigned short SHORTS[16] = {0, 1, 2, 3, 4, 5, 255, 256, 257, 511, 512, 4095, 4096, 65535, 3, 2};
static const float FLOATS[16] = {0.0f, 1.0f, 2.0f, 3.0f, 1.4f, 1.5f, 2.6f, -1.0f, 4.0f, 7.0f, 300.0f, 0.25f, 0.75f, 3.9f, 2.0f, 1.0f};

static void verdict(const char *name) {
    line(name, glGetError());
}

static BYTE *screen;

/* 面いっぱいにテクスチャを貼って、下の一行と二行目を書き出す。 */
static void drawn(const char *name) {
    glClearColor(0.25f, 0.5f, 0.75f, 0.5f);
    glClear(GL_COLOR_BUFFER_BIT);
    glBegin(7);
    glTexCoord2f(0.0f, 0.0f);
    glVertex2f(-1.0f, -1.0f);
    glTexCoord2f(1.0f, 0.0f);
    glVertex2f(1.0f, -1.0f);
    glTexCoord2f(1.0f, 1.0f);
    glVertex2f(1.0f, 1.0f);
    glTexCoord2f(0.0f, 1.0f);
    glVertex2f(-1.0f, 1.0f);
    glEnd();
    glFinish();
    verdict(name);
    dump(name, screen, 32, 8);
}

static void plain(void) {
    glTexParameteri(GL_TEXTURE_2D, 0x2800u, 0x2600);
    glTexParameteri(GL_TEXTURE_2D, 0x2801u, 0x2600);
}

/* 段 0 の問い合わせ。 */
static void level(const char *name, DWORD target) {
    static const DWORD NAMES[] = {0x1000u, 0x1001u, 0x1003u, 0x1005u, 0x805Cu, 0x805Du, 0x805Eu, 0x805Fu, 0x8060u, 0x8061u, 0x80EDu};
    DWORD i;
    for (i = 0; i < sizeof NAMES / sizeof NAMES[0]; i++) {
        int value = 0x5A5A5A5A;
        glGetTexLevelParameteriv(target, 0, NAMES[i], &value);
        put(name);
        put(" ");
        put_hex(NAMES[i]);
        put(" ");
        put_hex((DWORD)value);
        put(" ");
        put_hex(glGetError());
        put("\r\n");
    }
}

static void image(const char *name, DWORD format, DWORD type) {
    static BYTE bytes[1024];
    int i;
    for (i = 0; i < 1024; i++) {
        ((volatile BYTE *)bytes)[i] = 0xAB;
    }
    glGetTexImage(GL_TEXTURE_2D, 0, format, type, bytes);
    verdict(name);
    dump(name, bytes, 32, 2);
}

static void formats(void) {
    DWORD internal;
    for (internal = 0x80E2u; internal <= 0x80E7u; internal++) {
        glBindTexture(GL_TEXTURE_2D, internal);
        plain();
        glTexImage2D(GL_TEXTURE_2D, 0, (int)internal, 4, 4, 0, GL_COLOR_INDEX, GL_UNSIGNED_BYTE, source);
        line("internal", internal);
        verdict("put");
        level("level", GL_TEXTURE_2D);
        image("index", GL_COLOR_INDEX, GL_UNSIGNED_BYTE);
        image("short", GL_COLOR_INDEX, 0x1403u);
        table(GL_TEXTURE_2D, GL_RGBA, 4, GL_RGBA, GL_UNSIGNED_BYTE, COLORS);
        verdict("table");
        image("index_tabled", GL_COLOR_INDEX, GL_UNSIGNED_BYTE);
        drawn("quad");
        glTexImage2D(GL_TEXTURE_2D, 0, (int)internal, 4, 4, 0, GL_COLOR_INDEX, 0x1403u, SHORTS);
        verdict("put_short");
        image("kept_short", GL_COLOR_INDEX, 0x1405u);
        drawn("quad_short");
    }
}

static void kinds(void) {
    static const struct {
        DWORD internal;
        DWORD type;
        const void *data;
    } CASES[] = {
        {INDEX8, 0x1400u, source}, {INDEX8, 0x1402u, SHORTS}, {INDEX8, 0x1406u, FLOATS}, {INDEX8, 0x1A00u, source},
        {GL_RGBA, 0x1401u, source}, {4, 0x1401u, source}, {0x1909u, 0x1401u, source},
    };
    DWORD i;
    for (i = 0; i < sizeof CASES / sizeof CASES[0]; i++) {
        glBindTexture(GL_TEXTURE_2D, 100 + i);
        plain();
        glTexImage2D(GL_TEXTURE_2D, 0, (int)CASES[i].internal, 4, 4, 0, GL_COLOR_INDEX, CASES[i].type, CASES[i].data);
        line("kind", i);
        verdict("put");
        level("level", GL_TEXTURE_2D);
        image("index", GL_COLOR_INDEX, GL_UNSIGNED_BYTE);
        /* 番号でない段だけを色で読む (番号の段の色の読み戻しは、表の中の番号だけを within_table で読む)。 */
        if (CASES[i].internal != INDEX8) {
            image("color", GL_RGBA, GL_UNSIGNED_BYTE);
        }
        table(GL_TEXTURE_2D, GL_RGBA, 4, GL_RGBA, GL_UNSIGNED_BYTE, COLORS);
        drawn("quad");
    }
    /* 番号でないデータから番号の画像。 */
    glBindTexture(GL_TEXTURE_2D, 150);
    glTexImage2D(GL_TEXTURE_2D, 0, INDEX8, 4, 4, 0, GL_RGBA, GL_UNSIGNED_BYTE, source);
    verdict("index_from_rgba");
    level("index_from_rgba", GL_TEXTURE_2D);
    glTexImage2D(GL_PROXY_2D, 0, INDEX8, 4, 4, 0, GL_COLOR_INDEX, GL_UNSIGNED_BYTE, 0);
    verdict("proxy");
    level("proxy", GL_PROXY_2D);
}

/* 表の内部の形式と、混ぜ方。 */
static void mixes(void) {
    static const DWORD INNERS[] = {GL_RGBA, GL_RGB, 0x1909u, 0x1906u, 0x190Au, 0x8049u, 0x8050u};
    static const int MODES[] = {0x2100, 0x2101, 0x1E01, 0x0BE2};
    static const char *MODE_NAMES[] = {"modulate", "decal", "replace", "blend"};
    static const float ENV_COLOR[4] = {0.2f, 0.4f, 0.8f, 0.6f};
    DWORD i;
    DWORD k;
    glTexEnvfv(ENV, 0x2201u, ENV_COLOR);
    glColor4f(0.75f, 0.5f, 1.0f, 0.75f);
    for (i = 0; i < sizeof INNERS / sizeof INNERS[0]; i++) {
        glBindTexture(GL_TEXTURE_2D, 200 + i);
        plain();
        glTexImage2D(GL_TEXTURE_2D, 0, INDEX8, 4, 4, 0, GL_COLOR_INDEX, GL_UNSIGNED_BYTE, source);
        table(GL_TEXTURE_2D, INNERS[i], 4, GL_RGBA, GL_UNSIGNED_BYTE, COLORS);
        line("inner", INNERS[i]);
        verdict("table");
        for (k = 0; k < 4; k++) {
            glTexEnvi(ENV, 0x2200u, MODES[k]);
            drawn(MODE_NAMES[k]);
        }
    }
    glTexEnvi(ENV, 0x2200u, 0x2100);
    glColor4f(1.0f, 1.0f, 1.0f, 1.0f);
}

static void changes(void) {
    static const BYTE OTHER[8] = {9, 99, 199, 255, 66, 6, 166, 33};
    BYTE big[1024];
    int i;
    glBindTexture(GL_TEXTURE_2D, 300);
    plain();
    glTexImage2D(GL_TEXTURE_2D, 0, INDEX8, 4, 4, 0, GL_COLOR_INDEX, GL_UNSIGNED_BYTE, source);
    drawn("no_table");
    table(GL_TEXTURE_2D, GL_RGBA, 1, GL_RGBA, GL_UNSIGNED_BYTE, COLORS);
    drawn("one_color");
    table(GL_TEXTURE_2D, GL_RGBA, 2, GL_RGBA, GL_UNSIGNED_BYTE, COLORS);
    drawn("two_colors");
    table(GL_TEXTURE_2D, GL_RGBA, 4, GL_RGBA, GL_UNSIGNED_BYTE, COLORS);
    sub(GL_TEXTURE_2D, 1, 2, GL_RGBA, GL_UNSIGNED_BYTE, OTHER);
    drawn("replaced_colors");
    glTexSubImage2D(GL_TEXTURE_2D, 0, 1, 1, 2, 2, GL_COLOR_INDEX, GL_UNSIGNED_BYTE, source + 1);
    verdict("sub_image");
    drawn("replaced_indices");
    glTexSubImage2D(GL_TEXTURE_2D, 0, 0, 0, 1, 1, GL_RGBA, GL_UNSIGNED_BYTE, source);
    verdict("sub_rgba");
    drawn("sub_rgba");
    glTexParameteri(GL_TEXTURE_2D, 0x2800u, 0x2601);
    glTexParameteri(GL_TEXTURE_2D, 0x2801u, 0x2601);
    drawn("linear");
    plain();
    glPixelTransferi(0xD12u, 1);
    glPixelTransferi(0xD13u, 1);
    drawn("shift_at_draw");
    glTexImage2D(GL_TEXTURE_2D, 0, INDEX8, 4, 4, 0, GL_COLOR_INDEX, GL_UNSIGNED_BYTE, source);
    glPixelTransferi(0xD12u, 0);
    glPixelTransferi(0xD13u, 0);
    drawn("shift_at_put");
    image("shift_kept", GL_COLOR_INDEX, GL_UNSIGNED_BYTE);
    for (i = 0; i < 1024; i++) {
        big[i] = (BYTE)(i * 7 + 3);
    }
    table(GL_TEXTURE_2D, GL_RGBA, 256, GL_RGBA, GL_UNSIGNED_BYTE, big);
    verdict("big_table");
    drawn("big_table");
    glCopyTexImage2D(GL_TEXTURE_2D, 0, INDEX8, 0, 0, 4, 4, 0);
    verdict("copy_index");
    glCopyTexSubImage2D(GL_TEXTURE_2D, 0, 0, 0, 0, 0, 2, 2);
    verdict("copy_sub");
    drawn("after_copy");
}


/* 1D、縁、ミップ、画素の表、テクスチャの持ち主。 */
static void more(void) {
    static const float swaps[4] = {3.0f, 2.0f, 1.0f, 0.0f};
    static BYTE line_[8] = {0, 1, 2, 3, 3, 2, 1, 0};
    DWORD name = 401;
    DWORD i;
    glBindTexture(GL_TEXTURE_1D, 400);
    glTexParameteri(GL_TEXTURE_1D, 0x2800u, 0x2600);
    glTexParameteri(GL_TEXTURE_1D, 0x2801u, 0x2600);
    glTexImage1D(GL_TEXTURE_1D, 0, INDEX8, 8, 0, GL_COLOR_INDEX, GL_UNSIGNED_BYTE, line_);
    table(GL_TEXTURE_1D, GL_RGBA, 4, GL_RGBA, GL_UNSIGNED_BYTE, COLORS);
    verdict("one_d");
    glDisable(GL_TEXTURE_2D);
    glEnable(GL_TEXTURE_1D);
    drawn("one_d");
    glDisable(GL_TEXTURE_1D);
    glEnable(GL_TEXTURE_2D);

    glBindTexture(GL_TEXTURE_2D, 401);
    plain();
    glTexImage2D(GL_TEXTURE_2D, 0, INDEX8, 6, 6, 1, GL_COLOR_INDEX, GL_UNSIGNED_BYTE, source);
    verdict("border");
    level("border", GL_TEXTURE_2D);
    table(GL_TEXTURE_2D, GL_RGBA, 4, GL_RGBA, GL_UNSIGNED_BYTE, COLORS);
    glTexParameteri(GL_TEXTURE_2D, 0x2802u, 0x2900);
    glTexParameteri(GL_TEXTURE_2D, 0x2803u, 0x2900);
    glTexParameteri(GL_TEXTURE_2D, 0x2800u, 0x2601);
    glTexParameteri(GL_TEXTURE_2D, 0x2801u, 0x2601);
    drawn("border_linear");

    glBindTexture(GL_TEXTURE_2D, 402);
    glTexParameteri(GL_TEXTURE_2D, 0x2800u, 0x2600);
    glTexParameteri(GL_TEXTURE_2D, 0x2801u, 0x2700);
    glTexImage2D(GL_TEXTURE_2D, 0, INDEX8, 4, 4, 0, GL_COLOR_INDEX, GL_UNSIGNED_BYTE, source);
    table(GL_TEXTURE_2D, GL_RGBA, 4, GL_RGBA, GL_UNSIGNED_BYTE, COLORS);
    drawn("mip_missing");
    glTexImage2D(GL_TEXTURE_2D, 1, INDEX8, 2, 2, 0, GL_COLOR_INDEX, GL_UNSIGNED_BYTE, source);
    glTexImage2D(GL_TEXTURE_2D, 2, INDEX8, 1, 1, 0, GL_COLOR_INDEX, GL_UNSIGNED_BYTE, source + 2);
    drawn("mip_full");
    glTexImage2D(GL_TEXTURE_2D, 1, GL_RGBA, 2, 2, 0, GL_RGBA, GL_UNSIGNED_BYTE, source);
    drawn("mip_mixed");

    glBindTexture(GL_TEXTURE_2D, 403);
    plain();
    glPixelMapfv(0xC70u, 4, swaps);
    glPixelTransferi(0xD10u, 1);
    glTexImage2D(GL_TEXTURE_2D, 0, INDEX8, 4, 4, 0, GL_COLOR_INDEX, GL_UNSIGNED_BYTE, source);
    glPixelTransferi(0xD10u, 0);
    image("map_put", GL_COLOR_INDEX, GL_UNSIGNED_BYTE);
    glPixelTransferi(0xD10u, 1);
    image("map_get", GL_COLOR_INDEX, GL_UNSIGNED_BYTE);
    glPixelTransferi(0xD10u, 0);
    glPixelTransferi(0xD12u, 2);
    image("shift_get", GL_COLOR_INDEX, GL_UNSIGNED_BYTE);
    glPixelTransferi(0xD12u, 0);

    /* 表はテクスチャごと。消して作り直すと無くなる。 */
    table(GL_TEXTURE_2D, GL_RGBA, 4, GL_RGBA, GL_UNSIGNED_BYTE, COLORS);
    glDeleteTextures(1, &name);
    glBindTexture(GL_TEXTURE_2D, 401);
    plain();
    glTexImage2D(GL_TEXTURE_2D, 0, INDEX8, 4, 4, 0, GL_COLOR_INDEX, GL_UNSIGNED_BYTE, source);
    drawn("reborn");
    for (i = 0; i < 2; i++) {
        glBindTexture(GL_TEXTURE_2D, 0);
        plain();
        glTexImage2D(GL_TEXTURE_2D, 0, INDEX8, 4, 4, 0, GL_COLOR_INDEX, GL_UNSIGNED_BYTE, source);
        if (i == 0) {
            table(GL_TEXTURE_2D, GL_RGBA, 4, GL_RGBA, GL_UNSIGNED_BYTE, COLORS);
        }
        drawn("zero");
    }
}


/* 番号が色の表の中だけのときの色の読み戻しと、番号のテクスチャへの色の誤りの順。 */
static void within_table(void) {
    static BYTE few[16] = {0, 1, 2, 3, 3, 2, 1, 0, 1, 1, 2, 2, 3, 3, 0, 0};
    static const DWORD FORMATS[] = {GL_RGBA, GL_RGB, 0x1903u, 0x1906u, 0x1909u, 0x190Au, 0x80E1u};
    DWORD i;
    glBindTexture(GL_TEXTURE_2D, 500);
    plain();
    glTexImage2D(GL_TEXTURE_2D, 0, INDEX8, 4, 4, 0, GL_COLOR_INDEX, GL_UNSIGNED_BYTE, few);
    table(GL_TEXTURE_2D, GL_RGB, 4, GL_RGBA, GL_UNSIGNED_BYTE, COLORS);
    for (i = 0; i < sizeof FORMATS / sizeof FORMATS[0]; i++) {
        image("within", FORMATS[i], GL_UNSIGNED_BYTE);
    }
    image("within_float", GL_RGBA, 0x1406u);
    glPixelTransferf(0xD14u, 0.5f);
    image("within_scaled", GL_RGBA, GL_UNSIGNED_BYTE);
    glPixelTransferf(0xD14u, 1.0f);
    glTexSubImage2D(GL_TEXTURE_2D, 0, 3, 3, 4, 4, GL_RGBA, GL_UNSIGNED_BYTE, few);
    verdict("x_sub_rgba_past");
    glTexSubImage2D(GL_TEXTURE_2D, 0, 3, 3, 4, 4, GL_COLOR_INDEX, GL_UNSIGNED_BYTE, few);
    verdict("x_sub_index_past");
    glCopyTexSubImage2D(GL_TEXTURE_2D, 0, 3, 3, 0, 0, 4, 4);
    verdict("x_copy_sub_past");
    glBindTexture(GL_TEXTURE_2D, 501);
    glTexImage2D(GL_TEXTURE_2D, 0, GL_RGBA, 4, 4, 0, GL_RGBA, GL_UNSIGNED_BYTE, few);
    glTexSubImage2D(GL_TEXTURE_2D, 0, 0, 0, 2, 2, GL_COLOR_INDEX, GL_UNSIGNED_BYTE, few);
    verdict("x_index_into_rgba");
}

void entry(void) {
    HBITMAP bitmap;
    HDC dc;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    dc = gl_surface(32, FALSE, 8, 8, &bitmap, &screen);
    line("format", (DWORD)pick(dc, PFD_DRAW_TO_BITMAP, 32, PFD_TYPE_RGBA, 8));
    line("current", (DWORD)wglMakeCurrent(dc, wglCreateContext(dc)));
    table = (TableFn)wglGetProcAddress("glColorTableEXT");
    sub = (SubFn)wglGetProcAddress("glColorSubTableEXT");
    glEnable(GL_TEXTURE_2D);
    glPixelStorei(0xCF5u, 1);
    formats();
    kinds();
    mixes();
    changes();
    more();
    within_table();
    put("glpalidx: exit\r\n");
    ExitProcess(42);
}
