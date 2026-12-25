/*
 * テクスチャの名前と見つけ方の値の関数 (opengl32 の「GDI Generic」) のうち、kikizake の照合に無いところ。画像は渡さない。
 *
 * - none: 文脈の無いとき。
 * - inside: glBegin と glEnd の間の全ての関数。
 * - param.*: glTexParameter の全ての形と、値の丸め方と、誤り。読む関数の全ての型で読む。
 * - name.*: テクスチャの名前の付け方・消し方・覚えている印。
 * - attrib.*: glPushAttrib の GL_TEXTURE_BIT の写すもの。
 * - share.*: wglShareLists で分け合う文脈どうしの名前と値と、wglCopyContext の写すもの。
 */
#include "glbits.h"
#include "wgl.h"

#define BLANK 0x5A5A5A5Au
#define ONE 0xDE0u
#define TWO 0xDE1u

static void words(const void *values, DWORD n) {
    DWORD i;
    for (i = 0; i < n; i++) {
        put(" ");
        put_hex(((const volatile DWORD *)values)[i]);
    }
}

static void blank(void *values, DWORD n) {
    DWORD i;
    for (i = 0; i < n; i++) {
        ((volatile DWORD *)values)[i] = BLANK;
    }
}

/* 書かれた語まで。 */
static void written(const DWORD *values, DWORD n) {
    while (n > 0 && ((const volatile DWORD *)values)[n - 1] == BLANK) {
        n--;
    }
    words(values, n);
}

/* テクスチャの値の一つの名前を、二つの型で読む。 */
static void param(const char *name, DWORD target, DWORD which) {
    DWORD out[6];
    put(name);
    put(".");
    put_hex(which);
    blank(out, 6);
    glGetTexParameterfv(target, which, (float *)out);
    written(out, 6);
    put(" i");
    blank(out, 6);
    glGetTexParameteriv(target, which, (int *)out);
    written(out, 6);
    put(" ");
    put_hex(glGetError());
    put("\r\n");
}

static const DWORD PARAMS[] = {0x2800, 0x2801, 0x2802, 0x2803, 0x1004, 0x8066, 0x8067, 0x1000, 0x2804};
#define PARAM_COUNT (sizeof PARAMS / sizeof PARAMS[0])

static void all_params(const char *name, DWORD target) {
    DWORD i;
    for (i = 0; i < PARAM_COUNT; i++) {
        param(name, target, PARAMS[i]);
    }
}

static const float SINGLES[][4] = {
    {0x2600, 0.25f, 0.5f, 0.75f}, {0x2601, 1.5f, -0.5f, 0.1f}, {0x2700, 0, 0, 0},       {0x2703, 0, 0, 0},
    {0x2704, 0, 0, 0},            {0x2900, 0, 0, 0},           {0x2901, 0, 0, 0},       {0x2902, 0, 0, 0},
    {9728.4f, 0, 0, 0},           {9728.6f, 0, 0, 0},          {0.3f, 0.6f, 0.7f, 0.9f}, {-1.0f, 2.0f, 1e30f, -1e30f},
};
static const int WHOLES[][4] = {
    {0x2600, 0, 0, 0}, {0x2601, 1, 2, 3}, {0x2702, 0, 0, 0}, {0x2900, 0, 0, 0}, {0x2901, 0, 0, 0},
    {0x7FFFFFFF, 0x40000000, -5, -0x7FFFFFFF - 1}, {0x12345678, 0x01000001, 0x00FFFFFF, 0x55555555}, {-1, 0, 0, 0}, {1, 0, 0, 0},
};

static void params(void) {
    DWORD i;
    DWORD k;
    all_params("param.start.1d", ONE);
    all_params("param.start.2d", TWO);
    param("param.target", 0x8064, 0x2800);
    param("param.target", 0, 0x2804);
    for (k = 0; k < PARAM_COUNT; k++) {
        for (i = 0; i < sizeof SINGLES / sizeof SINGLES[0]; i++) {
            glTexParameterfv(TWO, PARAMS[k], SINGLES[i]);
            line("param.fv", glGetError());
            param("param.fv", TWO, PARAMS[k]);
            glTexParameterf(ONE, PARAMS[k], SINGLES[i][0]);
            line("param.f", glGetError());
            param("param.f", ONE, PARAMS[k]);
        }
        for (i = 0; i < sizeof WHOLES / sizeof WHOLES[0]; i++) {
            glTexParameteriv(TWO, PARAMS[k], WHOLES[i]);
            line("param.iv", glGetError());
            param("param.iv", TWO, PARAMS[k]);
            glTexParameteri(ONE, PARAMS[k], WHOLES[i][0]);
            line("param.i", glGetError());
            param("param.i", ONE, PARAMS[k]);
        }
    }
    glTexParameteri(0x8064, 0x2800, 0x2600);
    line("param.proxy", glGetError());
    glTexParameteriv(0, 0, WHOLES[0]);
    line("param.zero", glGetError());
}

static void made(const char *name, int count) {
    DWORD out[6];
    blank(out, 6);
    glGenTextures(count, out);
    put(name);
    written(out, 6);
    put(" ");
    put_hex(glGetError());
    put("\r\n");
}

static void resident(const char *name, int count, const DWORD *names) {
    BYTE flags[8];
    DWORD i;
    for (i = 0; i < 8; i++) {
        ((volatile BYTE *)flags)[i] = 0x5A;
    }
    put(name);
    put(" ");
    put_hex(glAreTexturesResident(count, names, flags));
    dump("", flags, 8, 1);
    line(name, glGetError());
}

static void bound(const char *name) {
    int one;
    int two;
    glGetIntegerv(0x8068, &one);
    glGetIntegerv(0x8069, &two);
    put(name);
    words(&one, 1);
    words(&two, 1);
    put(" ");
    put_hex(glGetError());
    put("\r\n");
}

static void names(void) {
    static const DWORD some[] = {3, 0, 9, 3, 77};
    static const DWORD tail[] = {4, 5};
    static const DWORD known[] = {5, 9};
    static const float weights[] = {0.25f, 0.5f, 2.0f, -1.0f, 0.75f};
    DWORD i;
    made("name.none", 0);
    made("name.negative", -1);
    made("name.three", 3);
    glBindTexture(TWO, 5);
    made("name.around", 2);
    made("name.after", 1);
    for (i = 0; i < 8; i++) {
        line("name.is", glIsTexture(i));
    }
    glBindTexture(ONE, 5);
    line("name.other", glGetError());
    glBindTexture(0x8064, 5);
    line("name.proxy", glGetError());
    glBindTexture(ONE, 9);
    bound("name.bound");
    glPrioritizeTextures(5, some, weights);
    line("name.weights", glGetError());
    param("name.weight", ONE, 0x8066);
    param("name.weight", TWO, 0x8066);
    glPrioritizeTextures(-1, some, weights);
    line("name.weights.negative", glGetError());
    resident("name.resident", 2, known);
    resident("name.resident.unknown", 5, some);
    resident("name.resident.none", 0, some);
    resident("name.resident.negative", -1, some);
    glDeleteTextures(-1, some);
    line("name.delete.negative", glGetError());
    glDeleteTextures(5, some);
    bound("name.delete");
    line("name.is.deleted", glIsTexture(9));
    glDeleteTextures(2, tail);
    bound("name.delete.more");
    made("name.again", 4);
    glBindTexture(TWO, 0xFFFFFFFFu);
    bound("name.last");
    line("name.is.last", glIsTexture(0xFFFFFFFFu));
    glBindTexture(TWO, 0);
    glBindTexture(ONE, 0);
    bound("name.default");
}

static void attribs(void) {
    static const float half[] = {0.5f, 0.5f, 0.5f, 0.5f};
    static const float full[] = {1.0f, 1.0f, 1.0f, 1.0f};
    static const DWORD gone[] = {21};
    glBindTexture(ONE, 20);
    glBindTexture(TWO, 21);
    glTexParameterfv(TWO, 0x1004, half);
    glPushAttrib(0x40000);
    glTexParameterfv(TWO, 0x1004, full);
    glTexParameteri(TWO, 0x2800, 0x2600);
    glBindTexture(TWO, 22);
    glTexParameterfv(TWO, 0x1004, full);
    glPopAttrib();
    line("attrib", glGetError());
    bound("attrib.bound");
    all_params("attrib.param", TWO);
    glBindTexture(TWO, 22);
    param("attrib.other", TWO, 0x1004);
    /* 積んだ後に消した名前と、もう一方の種類になった名前。 */
    glBindTexture(TWO, 21);
    glPushAttrib(0x40000);
    glTexParameterfv(TWO, 0x1004, full);
    glDeleteTextures(1, gone);
    bound("attrib.deleted");
    glPopAttrib();
    line("attrib.deleted", glGetError());
    bound("attrib.back");
    line("attrib.is", glIsTexture(21));
    all_params("attrib.new", TWO);
    glPushAttrib(0x40000);
    glBindTexture(TWO, 0);
    glDeleteTextures(1, gone);
    glBindTexture(ONE, 21);
    glPopAttrib();
    line("attrib.turned", glGetError());
    bound("attrib.turned");
    glBindTexture(ONE, 0);
    glBindTexture(TWO, 0);
}

static HGLRC other(HDC dc, const char *name) {
    HGLRC context = wglCreateContext(dc);
    line(name, context != NULL);
    return context;
}

/* 今の文脈から見える名前 1 から 4 と、名前 `name` の描き方。 */
static void seen(const char *name, DWORD of) {
    int value = -1;
    DWORD i;
    glBindTexture(TWO, of);
    glGetTexParameteriv(TWO, 0x2800, &value);
    glBindTexture(TWO, 0);
    put(name);
    for (i = 1; i < 5; i++) {
        put(glIsTexture(i) ? " +" : " -");
    }
    put(" ");
    put_hex(*(volatile DWORD *)&value);
    put(" ");
    put_hex(glGetError());
    put("\r\n");
}

/* wglShareLists と wglCopyContext と、名前と値。 */
static void shares(HDC dc) {
    static const DWORD one[] = {1};
    static const DWORD nine[] = {9};
    DWORD given;
    HGLRC first = other(dc, "share.first");
    HGLRC second = other(dc, "share.second");
    HGLRC third = other(dc, "share.third");
    HGLRC fourth = other(dc, "share.fourth");
    wglMakeCurrent(dc, first);
    glBindTexture(TWO, 1);
    glTexParameteri(TWO, 0x2800, 0x2600);
    wglMakeCurrent(NULL, NULL);
    line("share.named", (DWORD)wglShareLists(second, first));
    line("share.named.last", GetLastError());
    line("share.fresh", (DWORD)wglShareLists(first, second));
    wglMakeCurrent(dc, second);
    seen("share.unseen", 1);
    glBindTexture(TWO, 2);
    glTexParameteri(TWO, 0x2800, 0x2600);
    glBindTexture(TWO, 3);
    glDeleteTextures(1, one);
    wglMakeCurrent(dc, first);
    bound("share.deleted");
    glBindTexture(TWO, 0);
    seen("share.seen", 2);
    glGenTextures(1, &given);
    line("share.given", *(volatile DWORD *)&given);
    wglMakeCurrent(dc, third);
    glGenTextures(1, &given);
    wglMakeCurrent(NULL, NULL);
    line("share.given.named", (DWORD)wglShareLists(first, third));
    wglMakeCurrent(dc, fourth);
    glBindTexture(TWO, 9);
    glDeleteTextures(1, nine);
    wglMakeCurrent(NULL, NULL);
    line("share.emptied", (DWORD)wglShareLists(first, fourth));
    line("share.delete", (DWORD)wglDeleteContext(first));
    wglMakeCurrent(dc, second);
    seen("share.left", 2);
    bound("share.left.bound");
    glBindTexture(TWO, 2);
    glTexParameteri(TWO, 0x2801, 0x2600);
    wglMakeCurrent(NULL, NULL);
    wglDeleteContext(fourth);
    /* 今のものにしたことのある文脈へ、名前と値を写す。 */
    wglMakeCurrent(dc, third);
    glBindTexture(TWO, 7);
    wglMakeCurrent(NULL, NULL);
    line("share.copy", (DWORD)wglCopyContext(second, third, 0x40000));
    wglMakeCurrent(dc, third);
    bound("share.copied");
    all_params("share.copied", TWO);
    line("share.copied.is", glIsTexture(2) | (DWORD)glIsTexture(7) << 8);
    glBindTexture(TWO, 0);
    seen("share.copied.seen", 7);
    wglMakeCurrent(NULL, NULL);
    line("share.drop.third", (DWORD)wglDeleteContext(third));
    line("share.drop.second", (DWORD)wglDeleteContext(second));
}

/* 全ての関数を一度ずつ。文脈が無いときと、glBegin と glEnd の間のとき。 */
static void every(const char *name) {
    static DWORD out[16];
    static const DWORD some[] = {1, 2};
    static const float singles[] = {0x2600, 1, 1, 1};
    static const int wholes[] = {0x2600, 1, 1, 1};
#define INSIDE(call) if (is_inside) { glBegin(0); } call; if (is_inside) { glEnd(); } line(name, glGetError())
    BOOL is_inside = name[0] == 'i';
    blank(out, 16);
    INSIDE(glBindTexture(TWO, 30));
    INSIDE(glGenTextures(2, out));
    INSIDE(glDeleteTextures(2, some));
    INSIDE(out[2] = glIsTexture(1));
    INSIDE(glPrioritizeTextures(2, some, singles));
    INSIDE(out[3] = glAreTexturesResident(2, some, (BYTE *)&out[4]));
    INSIDE(glTexParameterf(TWO, 0x2800, 9728.0f));
    INSIDE(glTexParameterfv(TWO, 0x2800, singles));
    INSIDE(glTexParameteri(TWO, 0x2800, 0x2600));
    INSIDE(glTexParameteriv(TWO, 0x2800, wholes));
    INSIDE(glGetTexParameterfv(TWO, 0x2800, (float *)&out[5]));
    INSIDE(glGetTexParameteriv(TWO, 0x2800, (int *)&out[5]));
    put(name);
    words(out, 16);
    put("\r\n");
}


IMPORT void *WINAPI SetUnhandledExceptionFilter(void *filter);

/* 落ちた所を出して終わる。 */
static LONG WINAPI fell(void **pointers) {
    const DWORD *record = (const DWORD *)pointers[0];
    line("crash", record[0]);
    line("at", record[3]);
    ExitProcess(42);
    return 0;
}

void entry(void) {
    HBITMAP bitmap;
    BYTE *pixels;
    HDC dc;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    SetUnhandledExceptionFilter((void *)fell);
    every("none");
    dc = gl_surface(32, FALSE, 8, 4, &bitmap, &pixels);
    line("format", (DWORD)pick(dc, PFD_DRAW_TO_BITMAP, 32, PFD_TYPE_RGBA, 8));
    line("current", (DWORD)wglMakeCurrent(dc, wglCreateContext(dc)));
    bound("start");
    every("inside");
    params();
    names();
    attribs();
    {
        HGLRC held = wglGetCurrentContext();
        shares(dc);
        line("share.drop.held", (DWORD)wglDeleteContext(held));
    }
    put("gltexname: exit\r\n");
    ExitProcess(42);
}
