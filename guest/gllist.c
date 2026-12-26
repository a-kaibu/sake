/*
 * 表示リスト (opengl32 の「GDI Generic」)。
 *
 * - name.*: リストの名前の作り方と消し方と誤り。
 * - open.*: リストの始めと終わりの誤りの順と、作っている間の状態。
 * - call.*: 誤る呼び出しを、作るとき・呼ぶとき・作りながら行うときに、いつ誤りにするか。
 * - kept.*: ゲストのメモリの値を、いつ読むか。
 * - now.*: 作っている間に行い、リストに入れない呼び出し。
 * - many.*: 名前の並びの型ごとの読み方。
 * - deep.*: リストを呼ぶリスト。
 * - share.*: リストを分け合う文脈。
 */
#include "glbits.h"
#include "wgl.h"

#define ONE 0xDE0u
#define TWO 0xDE1u
#define COMPILE 0x1300u
#define PERFORM 0x1301u
#define COUNT(list) (sizeof(list) / sizeof(list)[0])
#define CALLS 52

static BYTE bytes[512];
static HDC dc;

static void word(DWORD value) {
    put(" ");
    put_hex(value);
}

static void errors(void) {
    int i;
    for (i = 0; i < 2; i++) {
        word(glGetError());
    }
}

static DWORD held(DWORD name) {
    int value = -1;
    glGetIntegerv(name, &value);
    return *(volatile DWORD *)&value;
}

/* 作っているリスト: 名前、作り方、名前の基。 */
static void state(const char *name) {
    put(name);
    word(held(0xB33));
    word(held(0xB30));
    word(held(0xB32));
    errors();
    put("\r\n");
}

static void single(const char *name, DWORD value) {
    put(name);
    word(value);
    errors();
    put("\r\n");
}

static void names(void) {
    static const int sizes[] = {0, 1, 3, -1, 0, 2, 1, 4};
    DWORD i;
    for (i = 0; i < COUNT(sizes); i++) {
        single("name.made", glGenLists(sizes[i]));
    }
    for (i = 0; i < 14; i++) {
        word(glIsList(i));
    }
    put("\r\n");
    glDeleteLists(3, 2);
    single("name.gone", glIsList(3));
    single("name.hole", glGenLists(3));
    single("name.hole", glGenLists(2));
    single("name.hole", glGenLists(1));
    glDeleteLists(1, -1);
    single("name.under", glIsList(1));
    glDeleteLists(0, 0);
    single("name.none", glIsList(0));
    glDeleteLists(1, 0x7FFFFFFF);
    single("name.all", glIsList(1));
    glNewList(0x80000001u, COMPILE);
    glEndList();
    glNewList(0xFFFFFFF0u, COMPILE);
    glEndList();
    single("name.high", glIsList(0x80000001u));
    single("name.high", glGenLists(1));
    glDeleteLists(0xFFFFFFF0u, 0x20);
    single("name.wrap", glIsList(0xFFFFFFF0u));
    single("name.wrap", glIsList(1));
    glDeleteLists(0x80000001u, 1);
    single("name.high", glIsList(0x80000001u));
    glDeleteLists(0, 0x7FFFFFFF);
    glNewList(5, COMPILE);
    glEndList();
    single("name.after", glGenLists(4));
    single("name.after", glGenLists(5));
    single("name.after", glGenLists(0x7FFFFFFF));
    single("name.after", glGenLists(1));
    glDeleteLists(0, 0x7FFFFFFF);
}

static void opens(void) {
    static const DWORD modes[] = {COMPILE, PERFORM, 0x1302, 0};
    DWORD i;
    glEndList();
    single("open.end", 0);
    for (i = 0; i < COUNT(modes); i++) {
        glNewList(0, modes[i]);
        state("open.zero");
        glNewList(7, modes[i]);
        state("open.mode");
        single("open.is", glIsList(7));
        glNewList(8, modes[i]);
        state("open.twice");
        glNewList(0, modes[i]);
        state("open.twice.zero");
        glEndList();
        state("open.done");
        single("open.is", glIsList(7));
        glDeleteLists(7, 1);
        glBegin(4);
        glNewList(7, modes[i]);
        glEnd();
        state("open.inside");
        glEndList();
        single("open.end", 0);
    }
    glNewList(7, PERFORM);
    glBegin(0);
    glEndList();
    glEnd();
    state("open.end.inside");
    glEndList();
    state("open.end.after");
    glNewList(7, COMPILE);
    glBegin(0);
    glEndList();
    state("open.end.kept");
    glEnd();
    single("open.end.kept", 0);
    glBegin(0);
    single("open.begin", glGenLists(1));
    single("open.begin", glIsList(7));
    glDeleteLists(7, 1);
    glListBase(9);
    single("open.begin", 0);
    glEnd();
    state("open.begin");
    /* 作っている間に、前の同じ名前のリストを呼び、消す。 */
    glNewList(7, COMPILE);
    glLineWidth(3.0f);
    glEndList();
    glLineWidth(1.0f);
    glNewList(7, PERFORM);
    glCallList(7);
    single("open.old", held(0xB21));
    glDeleteLists(7, 1);
    single("open.old", glIsList(7));
    glLineWidth(5.0f);
    single("open.gen", glGenLists(7));
    glEndList();
    single("open.old", glIsList(7));
    glLineWidth(1.0f);
    glCallList(7);
    single("open.new", held(0xB21));
    glLineWidth(1.0f);
    glDeleteLists(0, 100);
}

/* 誤りか、状態で誤りになる呼び出し。 */
static void call_of(int which) {
    static const float reals[] = {0.5f, 0.25f, 1.0f, 2.0f};
    static const float far_away[] = {0.0f, 0.0f, 9.0f, 1.0f};
    static const DWORD some[] = {1, 2, 3, 4};
    static const double planes[] = {1.0, 2.0, 3.0, 4.0};
    switch (which) {
    case 0: glEnable(0); break;
    case 1: glEnable(0x8074); break;
    case 2: glBegin(10); break;
    case 3: glEnd(); break;
    case 4: glLightfv(0x4000, 0, reals); break;
    case 5: glLightfv(0, 0x1200, reals); break;
    case 6: glMaterialfv(0x404, 0, reals); break;
    case 7: glMaterialfv(0, 0x1200, reals); break;
    case 8: glMaterialf(0x404, 0x1601, 200.0f); break;
    case 9: glMaterialf(0x404, 0x1200, 1.0f); break;
    case 10: glFogfv(0, reals); break;
    case 11: glFogf(0xB66, 1.0f); break;
    case 12: glLightModelfv(0, reals); break;
    case 13: glLightf(0x4000, 0x1202, 1.0f); break;
    case 14: glClipPlane(0, planes); break;
    case 15: glTexParameterfv(TWO, 0, reals); break;
    case 16: glTexParameteri(TWO, 0x2800, 5); break;
    case 17: glTexParameterfv(0, 0x1004, reals); break;
    case 18: glTexEnvfv(0x2300, 0, reals); break;
    case 19: glTexEnvi(0x2300, 0x2200, 5); break;
    case 20: glTexGenfv(0x2000, 0, reals); break;
    case 21: glTexGeni(0x2000, 0x2500, 5); break;
    case 22: glDrawPixels(-1, 1, GL_RGBA, GL_UNSIGNED_BYTE, bytes); break;
    case 23: glDrawPixels(1, 1, 0, GL_UNSIGNED_BYTE, bytes); break;
    case 24: glDrawPixels(1, 1, GL_RGBA, 0, bytes); break;
    case 25: glDrawPixels(1, 1, GL_RGBA, 0x1A00, bytes); break;
    case 26: glDrawPixels(1, 1, 0, 0, bytes); break;
    case 27: glBitmap(-1, 1, 0.0f, 0.0f, 0.0f, 0.0f, bytes); break;
    case 28: glTexImage2D(TWO, 0, 4, 3, 2, 0, GL_RGBA, GL_UNSIGNED_BYTE, bytes); break;
    case 29: glTexImage2D(TWO, 0, 4, 2, 2, 0, GL_RGBA, 0, bytes); break;
    case 30: glTexImage2D(TWO, 0, 4, 2, 2, 0, 0, GL_UNSIGNED_BYTE, bytes); break;
    case 31: glTexImage2D(0, 0, 4, 2, 2, 0, GL_RGBA, GL_UNSIGNED_BYTE, bytes); break;
    case 32: glTexImage2D(TWO, -1, 4, 2, 2, 0, GL_RGBA, GL_UNSIGNED_BYTE, bytes); break;
    case 33: glTexImage2D(TWO, 0, 9, 2, 2, 0, GL_RGBA, GL_UNSIGNED_BYTE, bytes); break;
    case 34: glTexImage2D(TWO, 0, 4, 2, 2, 2, GL_RGBA, GL_UNSIGNED_BYTE, bytes); break;
    case 35: glTexImage1D(ONE, 0, 4, -1, 0, GL_RGBA, GL_UNSIGNED_BYTE, bytes); break;
    case 36: glTexImage1D(ONE, 0, 4, 2, 0, GL_RGBA, 0x1A00, bytes); break;
    case 37: glTexSubImage2D(TWO, 5, 0, 0, 1, 1, GL_RGBA, GL_UNSIGNED_BYTE, bytes); break;
    case 38: glTexSubImage2D(TWO, 5, 0, 0, 1, 1, 0, GL_UNSIGNED_BYTE, bytes); break;
    case 39: glTexSubImage1D(ONE, 0, 0, -1, GL_RGBA, GL_UNSIGNED_BYTE, bytes); break;
    case 40: glPixelMapfv(0, 1, reals); break;
    case 41: glPixelMapfv(0xC76, 3, reals); break;
    case 42: glPixelMapfv(0xC76, 0, reals); break;
    case 43: glPixelMapuiv(0xC70, -1, some); break;
    case 44: glPrioritizeTextures(-1, some, reals); break;
    case 45: glCallLists(-1, GL_UNSIGNED_BYTE, some); break;
    case 46: glCallLists(1, 0, some); break;
    case 47: glCallLists(-1, 0, some); break;
    case 48: glPopMatrix(); break;
    case 49: glPopAttrib(); break;
    case 50: glRasterPos4fv(far_away); glDrawPixels(1, 1, 0, 0, bytes); break;
    case 51: glBindTexture(ONE, 3); glBindTexture(TWO, 3); glDeleteTextures(1, &some[2]); break;
    default: break;
    }
}

static void calls(void) {
    int which;
    for (which = 0; which < CALLS; which++) {
        put("call");
        word((DWORD)which);
        glNewList(3, COMPILE);
        call_of(which);
        errors();
        glEndList();
        put(" /");
        errors();
        put(" call");
        glCallList(3);
        errors();
        glNewList(4, PERFORM);
        call_of(which);
        put(" both");
        errors();
        glEndList();
        glCallList(4);
        errors();
        glBegin(0);
        glCallList(3);
        glEnd();
        put(" inside");
        errors();
        put("\r\n");
        glDeleteLists(1, 100);
    }
}

static void texels(const char *name) {
    static BYTE out_bytes[16];
    int i;
    for (i = 0; i < 16; i++) {
        ((volatile BYTE *)out_bytes)[i] = 0x5A;
    }
    glGetTexImage(TWO, 0, GL_RGBA, GL_UNSIGNED_BYTE, out_bytes);
    dump(name, out_bytes, 16, 1);
    single(name, 0);
}

static void fill(BYTE step) {
    int i;
    for (i = 0; i < 512; i++) {
        ((volatile BYTE *)bytes)[i] = (BYTE)(i * step + 7);
    }
}

/* 作った後に変えたメモリと、画像の並びと、画素の変え方。 */
static void kept(void) {
    static const DWORD stores[] = {0xCF0, 0xCF1, 0xCF2, 0xCF3, 0xCF4, 0xCF5};
    static const DWORD kinds[] = {0x1400, 0x1401, 0x1402, 0x1403, 0x1404, 0x1405, GL_FLOAT};
    float value[4];
    float back[4];
    BYTE pattern[128];
    DWORD i;
    int j;
    for (i = 0; i < COUNT(stores); i++) {
        fill(29);
        glPixelStorei(stores[i], i < 2 ? 1 : 2);
        glNewList(1, COMPILE);
        glTexImage2D(TWO, 0, 4, 2, 2, 0, 0x1907, 0x1403, bytes);
        glPixelStorei(0xCF5, 8);
        glPolygonStipple(bytes);
        glEndList();
        fill(3);
        glPixelStorei(stores[i], stores[i] == 0xCF5 ? 4 : 0);
        glCallList(1);
        glPixelStorei(0xCF5, 4);
        line("kept.store", stores[i]);
        texels("kept.image");
        glGetPolygonStipple(pattern);
        dump("kept.stipple", pattern, 128, 1);
    }
    for (i = 0; i < COUNT(kinds); i++) {
        fill(29);
        glNewList(1, COMPILE);
        glTexImage2D(TWO, 0, 4, 2, 2, 0, GL_RGBA, kinds[i], bytes);
        glTexSubImage2D(TWO, 0, 1, 1, 1, 1, 0x1909, kinds[i], bytes + 100);
        glEndList();
        fill(3);
        glPixelTransferf(0xD14, 0.5f);
        glCallList(1);
        glPixelTransferf(0xD14, 1.0f);
        line("kept.kind", kinds[i]);
        texels("kept.kind");
    }
    glNewList(1, COMPILE);
    glTexImage2D(TWO, 0, 4, 2, 2, 0, GL_RGBA, GL_UNSIGNED_BYTE, NULL);
    glEndList();
    glCallList(1);
    texels("kept.null");
    glNewList(1, COMPILE);
    glTexImage2D(0x8064, 0, 4, 2, 2, 0, GL_RGBA, GL_UNSIGNED_BYTE, bytes);
    glTexImage1D(0x8063, 0, 4, 4, 0, GL_RGBA, GL_UNSIGNED_BYTE, bytes);
    for (j = 0; j < 2; j++) {
        int width = -1;
        glGetTexLevelParameteriv(j == 0 ? 0x8064 : 0x8063, 0, 0x1000, &width);
        single("kept.proxy", *(volatile DWORD *)&width);
    }
    glEndList();
    for (j = 0; j < 4; j++) {
        ((volatile float *)value)[j] = 0.25f * (float)j;
    }
    glNewList(1, COMPILE);
    glLightfv(0x4000, 0x1200, value);
    glPixelMapfv(0xC76, 2, value);
    glColor4fv(value);
    glEndList();
    for (j = 0; j < 4; j++) {
        ((volatile float *)value)[j] = 9.0f;
    }
    glCallList(1);
    glGetLightfv(0x4000, 0x1200, back);
    dump("kept.light", (const BYTE *)back, 16, 1);
    glGetPixelMapfv(0xC76, back);
    dump("kept.map", (const BYTE *)back, 8, 1);
    glGetFloatv(0xB00, back);
    dump("kept.color", (const BYTE *)back, 16, 1);
    single("kept", 0);
}

static void immediate(void) {
    DWORD given = 0;
    int size = 0;
    BYTE pixel[4];
    glNewList(1, COMPILE);
    glPixelStorei(0xCF2, 5);
    single("now.store", held(0xCF2));
    glPixelStorei(0xCF2, 0);
    glGenTextures(1, &given);
    single("now.texture", *(volatile DWORD *)&given);
    glBindTexture(TWO, given);
    single("now.bind", held(0x8069));
    single("now.is", glIsTexture(given));
    glDeleteTextures(1, &given);
    single("now.is", glIsTexture(given));
    glEnable(0xB71);
    single("now.enable", glIsEnabled(0xB71));
    glListBase(44);
    single("now.base", held(0xB32));
    glReadPixels(0, 0, 1, 1, GL_RGBA, 0, pixel);
    single("now.read", 0);
    glFlush();
    glFinish();
    glGetIntegerv(0, &size);
    single("now.get", 0);
    glEndList();
    single("now.end", held(0xB32));
    glCallList(1);
    single("now.call", held(0xB32));
    single("now.call", held(0x8069));
    single("now.call", glIsEnabled(0xB71));
    glPushAttrib(0x20000);
    glListBase(3);
    glPopAttrib();
    single("now.pushed", held(0xB32));
    glDisable(0xB71);
    glListBase(0);
    glDeleteLists(1, 1);
    glBindTexture(TWO, 0);
}

/* 呼ばれたリストの順を、線の模様の倍率で見る: 前の値の 3 倍に自分の番号を足した余り。 */
static void number_of(DWORD name, int factor) {
    glNewList(name, COMPILE);
    glTranslatef((float)factor, 0.0f, 0.0f);
    glScalef(2.0f, 1.0f, 1.0f);
    glEndList();
}

static DWORD trace(void) {
    float matrix[16];
    glGetFloatv(0xBA6, matrix);
    glLoadIdentity();
    return ((volatile DWORD *)matrix)[12];
}

static void many(void) {
    static const DWORD kinds[] = {0x1400, 0x1401, 0x1402, 0x1403, 0x1404, 0x1405, GL_FLOAT, 0x1407, 0x1408, 0x1409, 0x140A};
    static const BYTE lists[24] = {1, 2, 0, 3, 0, 0, 0, 0, 1, 0, 2, 0};
    static const BYTE high[] = {0xFF, 0xFE, 0xFF, 0xFF, 0xFF, 0xFF};
    static const float parts[] = {1.9f, -0.5f, 2.0f, 3.99f, -1.0f, 1e20f, 4294967296.0f};
    DWORD i;
    glMatrixMode(0x1700);
    glLoadIdentity();
    for (i = 1; i <= 8; i++) {
        number_of(i, (int)i);
    }
    number_of(0x100, 9);
    number_of(0x102, 10);
    number_of(0x201, 11);
    number_of(0x10203, 12);
    number_of(0xFFFFFFFEu, 13);
    number_of(0xFFFFu, 14);
    trace();
    for (i = 0; i < COUNT(kinds); i++) {
        glCallLists(3, kinds[i], lists);
        single("many", trace());
        glListBase(2);
        glCallLists(4, kinds[i], lists + (i & 1));
        single("many.base", trace());
        glCallLists(2, kinds[i] == GL_FLOAT ? 0x1401 : kinds[i], high);
        single("many.high", trace());
        glListBase(0xFFFFFFFFu);
        glCallLists(4, kinds[i], lists);
        single("many.wrap", trace());
        glListBase(0);
    }
    glCallLists(5, GL_FLOAT, parts);
    single("many.real", trace());
    glCallLists(2, GL_FLOAT, parts + 5);
    single("many.huge", trace());
    glCallLists(0, 0, NULL);
    single("many.none", trace());
    glCallLists(0, 0x1401, NULL);
    single("many.none", trace());
    /* 並びはいつ読むか、基はいつ足すか。 */
    fill(0);
    ((volatile BYTE *)bytes)[0] = 1;
    ((volatile BYTE *)bytes)[1] = 2;
    glListBase(1);
    glNewList(20, COMPILE);
    glCallLists(2, 0x1401, bytes);
    glListBase(4);
    glCallLists(2, 0x1401, bytes);
    glEndList();
    ((volatile BYTE *)bytes)[0] = 5;
    glListBase(3);
    glCallList(20);
    single("many.kept", trace());
    single("many.kept", held(0xB32));
    /* 呼ばれたリストが基を変える。 */
    glNewList(9, COMPILE);
    glListBase(2);
    glEndList();
    glListBase(0);
    ((volatile BYTE *)bytes)[0] = 9;
    ((volatile BYTE *)bytes)[1] = 1;
    glCallLists(2, 0x1401, bytes);
    single("many.moved", trace());
    glListBase(0);
    glBegin(0);
    glCallLists(1, 0, bytes);
    glCallLists(1, 0x1401, bytes);
    glCallList(77);
    glEnd();
    single("many.inside", held(0xB32));
    glListBase(0);
}

static void deep(void) {
    DWORD i;
    single("deep.limit", held(0xB31));
    glNewList(30, COMPILE);
    glTranslatef(1.0f, 0.0f, 0.0f);
    glCallList(30);
    glTranslatef(100.0f, 0.0f, 0.0f);
    glEndList();
    glCallList(30);
    single("deep.self", trace());
    glNewList(31, PERFORM);
    glTranslatef(1.0f, 0.0f, 0.0f);
    glCallList(31);
    glCallList(30);
    glEndList();
    single("deep.made", trace());
    glCallList(31);
    single("deep.made", trace());
    /* リストの中の図形と、リストをまたぐ図形。 */
    glNewList(32, COMPILE);
    glBegin(0);
    glEndList();
    glNewList(33, COMPILE);
    glVertex2f(0.0f, 0.0f);
    glEnd();
    glEndList();
    glCallList(32);
    single("deep.begin", held(0xB31));
    glCallList(33);
    single("deep.end", held(0xB31));
    glNewList(34, COMPILE);
    glCallList(32);
    glCallList(33);
    glEndList();
    glCallList(34);
    single("deep.across", 0);
    /* 呼んでいるリストが呼ぶリストを消してある。 */
    glDeleteLists(33, 1);
    glCallList(34);
    single("deep.gone", held(0xB31));
    glEnd();
    single("deep.gone", 0);
    for (i = 30; i < 35; i++) {
        glDeleteLists(i, 1);
    }
}

static void share(HGLRC first) {
    HGLRC second = wglCreateContext(dc);
    HGLRC third = wglCreateContext(dc);
    int i;
    glNewList(40, COMPILE);
    glLineWidth(2.0f);
    glEndList();
    line("share", (DWORD)wglShareLists(first, second));
    glNewList(41, COMPILE);
    glLineWidth(4.0f);
    glEndList();
    glNewList(42, COMPILE);
    glListBase(6);
    wglMakeCurrent(dc, second);
    single("share.is", glIsList(40));
    single("share.is", glIsList(41));
    single("share.is", glIsList(42));
    glCallList(41);
    single("share.call", held(0xB21));
    state("share.state");
    single("share.made", glGenLists(2));
    glNewList(42, COMPILE);
    glListBase(8);
    glEndList();
    glDeleteLists(41, 1);
    wglMakeCurrent(dc, first);
    state("share.state");
    single("share.is", glIsList(41));
    glCallList(41);
    glCallList(42);
    state("share.old");
    glEndList();
    glCallList(42);
    state("share.new");
    /* リストのある文脈には、後から分けられない。 */
    wglMakeCurrent(dc, third);
    glNewList(1, COMPILE);
    glEndList();
    wglMakeCurrent(dc, first);
    SetLastError(0x5A5A);
    line("share.late", (DWORD)wglShareLists(first, third));
    line("share.late", GetLastError());
    wglMakeCurrent(dc, third);
    glDeleteLists(1, 1);
    wglMakeCurrent(dc, first);
    SetLastError(0x5A5A);
    line("share.empty", (DWORD)wglShareLists(first, third));
    line("share.empty", GetLastError());
    wglMakeCurrent(NULL, NULL);
    line("share.gone", (DWORD)wglDeleteContext(first));
    wglMakeCurrent(dc, second);
    single("share.left", glIsList(40));
    for (i = 1; i < 4; i++) {
        single("share.left", glIsList((DWORD)i));
    }
    wglMakeCurrent(NULL, NULL);
}

/* リストの中の glRasterPos を、glBegin と glEnd の間で呼ぶ。 */
static void placed(void) {
    float now[4];
    glRasterPos2f(0.0f, 0.0f);
    glNewList(50, COMPILE);
    glRasterPos2f(0.5f, 0.25f);
    glEndList();
    glBegin(0);
    glCallList(50);
    glEnd();
    glGetFloatv(0xB07, now);
    put("placed");
    word(((volatile DWORD *)now)[0]);
    word(((volatile DWORD *)now)[1]);
    errors();
    put("\r\n");
    glDeleteLists(50, 1);
}

/* 二つの誤りを持つリストを、glBegin と glEnd の間で呼んで、どちらが残るかを見る。 */
static void first_of(int which) {
    static BYTE pixel[4];
    static DWORD none[1];
    static const float one[] = {1.0f};
    glNewList(51, COMPILE);
    if (which == 0) { glEnable(0xB60); glDrawPixels(1, 1, 0, 0, pixel); }
    if (which == 1) { glDrawPixels(1, 1, 0, 0, pixel); glEnable(0xB60); }
    if (which == 2) { glRasterPos2f(0.0f, 0.0f); glDrawPixels(1, 1, 0, 0, pixel); }
    if (which == 3) { glDrawPixels(1, 1, 0, 0, pixel); glRasterPos2f(0.0f, 0.0f); }
    if (which == 4) { glEnable(0xB60); glCallLists(-1, GL_UNSIGNED_BYTE, none); }
    if (which == 5) { glEnable(0xB60); glPixelMapfv(0, 1, one); }
    glEndList();
    glBegin(0);
    glCallList(51);
    glEnd();
    put("first");
    word((DWORD)which);
    errors();
    put("\r\n");
    glDeleteLists(51, 1);
    glDisable(0xB60);
}

/* 前の誤りがあるときに、リストの誤りが替わるかを見る。 */
static void over(int which) {
    static BYTE pixel[4];
    static DWORD none[1];
    static const float one[] = {1.0f};
    if (which == 0 || which == 1) {
        glNewList(52, PERFORM);
        glEnable(0);
        if (which == 0) { glCallLists(-1, GL_UNSIGNED_BYTE, none); }
        if (which == 1) { glDrawPixels(-1, 1, GL_RGBA, GL_UNSIGNED_BYTE, pixel); }
        glEndList();
    } else {
        glNewList(52, COMPILE);
        if (which == 2 || which == 5) { glDrawPixels(-1, 1, GL_RGBA, GL_UNSIGNED_BYTE, pixel); }
        if (which == 3) { glDrawPixels(1, 1, 0, 0, pixel); glCallLists(-1, GL_UNSIGNED_BYTE, none); }
        if (which == 4) { glEnable(0xB60); glFogfv(0, one); }
        glEndList();
        if (which == 2) {
            glEnable(0);
        }
        if (which == 5) {
            glBegin(10);
        }
        if (which == 4) {
            glBegin(0);
        }
        glCallList(52);
        if (which == 4) {
            glEnd();
        }
    }
    if (which == 6) {
        glEnable(0);
        glCallLists(-1, GL_UNSIGNED_BYTE, none);
    }
    put("over");
    word((DWORD)which);
    errors();
    put("\r\n");
    glDeleteLists(52, 1);
    glDisable(0xB60);
}

void entry(void) {
    HBITMAP bitmap;
    HGLRC context;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    dc = gl_dib(32, 8, 8, &bitmap);
    line("format", (DWORD)pick(dc, PFD_DRAW_TO_BITMAP, 32, 0, 0));
    context = wglCreateContext(dc);
    line("current", (DWORD)wglMakeCurrent(dc, context));
    names();
    opens();
    calls();
    kept();
    immediate();
    many();
    deep();
    placed();
    {
        int which;
        for (which = 0; which < 6; which++) {
            first_of(which);
        }
        for (which = 0; which < 7; which++) {
            over(which);
        }
    }
    share(context);
    put("gllist: exit\r\n");
    ExitProcess(42);
}
