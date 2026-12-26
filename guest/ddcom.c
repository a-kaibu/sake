/*
 * CoCreateInstance で作る DirectDraw とクリッパー、Initialize の前後の方法、DirectDrawEnumerateW・ExW。
 * 協調レベルは DDSCL_NORMAL で、画面には出さない。
 */
#include "out.h"
#include "user.h"
#include "ddraw.h"

IMPORT HRESULT WINAPI CoInitialize(LPVOID reserved);
IMPORT HRESULT WINAPI CoCreateInstance(const GUID *clsid, void *outer, DWORD context, const GUID *iid, void **object);
IMPORT DWORD WINAPI DirectDrawEnumerateW(void *callback, void *context);
IMPORT DWORD WINAPI DirectDrawEnumerateExW(void *callback, void *context, DWORD flags);

typedef HRESULT(WINAPI *QIFN)(void *self, const void *iid, void **out);
typedef DWORD(WINAPI *REFFN)(void *self);
typedef HRESULT(WINAPI *NOARG)(void *self);
typedef HRESULT(WINAPI *ONEFN)(void *self, const void *arg);
typedef HRESULT(WINAPI *COOP)(void *self, void *window, DWORD level);
typedef HRESULT(WINAPI *CSB)(void *self, const void *desc, void **out, void *outer);
typedef HRESULT(WINAPI *SETWN)(void *self, DWORD flags, void *window);
typedef HRESULT(WINAPI *CLIPINIT)(void *self, void *draw, DWORD flags);

static const GUID CLSID_DRAW = {0xd7b70ee0u, 0x4340, 0x11cf, {0xb0, 0x63, 0x00, 0x20, 0xaf, 0xc2, 0xcd, 0x35}};
static const GUID CLSID_DRAW7 = {0x3c305196u, 0x50db, 0x11d3, {0x9c, 0xfe, 0x00, 0xc0, 0x4f, 0xd9, 0x30, 0xc5}};
static const GUID CLSID_CLIPPER = {0x593817a0u, 0x7db3, 0x11cf, {0xa2, 0xde, 0x00, 0xaa, 0x00, 0xb9, 0x33, 0x56}};
static const GUID IID_DRAW = {0x6c14db80u, 0xa733, 0x11ce, {0xa5, 0x21, 0x00, 0x20, 0xaf, 0x0b, 0xe5, 0x60}};
static const GUID IID_DRAW4 = {0x9c59509au, 0x39bd, 0x11d1, {0x8c, 0x4a, 0x00, 0xc0, 0x4f, 0xd9, 0x30, 0xc5}};
static const GUID IID_DRAW7 = {0x15e65ec0u, 0x3b9c, 0x11d2, {0xb9, 0x2f, 0x00, 0x60, 0x97, 0x97, 0xea, 0x5b}};
static const GUID IID_CLIPPER = {0x6c14db85u, 0xa733, 0x11ce, {0xa5, 0x21, 0x00, 0x20, 0xaf, 0x0b, 0xe5, 0x60}};

static void **table(void *object) {
    return *(void ***)object;
}

static DWORD release(void *object) {
    return ((REFFN)table(object)[2])(object);
}

static void word(const char *name, DWORD value) {
    put(" ");
    put(name);
    put("=");
    put_hex(value);
}

/* 面を一つ作って捨てる。 */
static void surface(void *draw, DWORD size) {
    DWORD desc[31];
    void *made = NULL;
    HRESULT hr;
    DWORD i;
    for (i = 0; i < 31; i++) {
        desc[i] = 0;
    }
    desc[0] = size;
    desc[1] = 7;
    desc[2] = 4;
    desc[3] = 4;
    desc[26] = 0x840;
    hr = ((CSB)table(draw)[6])(draw, desc, &made, NULL);
    word("surface", (DWORD)hr);
    if (hr == 0) {
        word("release", release(made));
    }
}

static const GUID IID_ROOT1 = {0x3bba0080u, 0x2421, 0x11cf, {0xa3, 0x1a, 0x00, 0xaa, 0x00, 0xb9, 0x33, 0x56}};
static const GUID IID_ROOT3 = {0xbb223240u, 0xe72b, 0x11d0, {0xa9, 0xb4, 0x00, 0xaa, 0x00, 0xc0, 0x99, 0x3e}};
static const GUID IID_ROOT7 = {0xf5049e77u, 0x4861, 0x11d2, {0xa4, 0x07, 0x00, 0xa0, 0xc9, 0x06, 0x29, 0xa8}};

/* 初期化の後に、ほかの版と Direct3D を問い合わせる。 */
static void asks(void *draw) {
    static const GUID *const WANTED[5] = {&IID_DRAW, &IID_DRAW7, &IID_ROOT1, &IID_ROOT3, &IID_ROOT7};
    DWORD i;
    for (i = 0; i < 5; i++) {
        void *got = NULL;
        word("ask", i);
        word("hr", (DWORD)((QIFN)table(draw)[0])(draw, WANTED[i], &got));
        if (got != NULL) {
            word("release", release(got));
        }
    }
}

static void draw_of(const char *name, const GUID *clsid, const GUID *iid, DWORD size) {
    void *draw = (void *)0xccccccccu;
    void *same = NULL;
    HRESULT hr = CoCreateInstance(clsid, NULL, 1, iid, &draw);
    put(name);
    word("create", (DWORD)hr);
    if (hr != 0) {
        word("out", (DWORD)draw);
        put("\r\n");
        return;
    }
    word("addref", ((REFFN)table(draw)[1])(draw));
    word("release", release(draw));
    word("qi", (DWORD)((QIFN)table(draw)[0])(draw, iid, &same));
    if (same != NULL) {
        word("same", same == draw);
        word("release", release(same));
    }
    word("cooperative", (DWORD)((COOP)table(draw)[20])(draw, NULL, 8));
    surface(draw, size);
    word("mode", (DWORD)((ONEFN)table(draw)[12])(draw, NULL));
    put("\r\n");
    word("initialize", (DWORD)((ONEFN)table(draw)[18])(draw, NULL));
    word("again", (DWORD)((ONEFN)table(draw)[18])(draw, NULL));
    word("cooperative", (DWORD)((COOP)table(draw)[20])(draw, NULL, 8));
    surface(draw, size);
    asks(draw);
    word("end", release(draw));
    put("\r\n");
}

static void clipper(void) {
    void *made = (void *)0xccccccccu;
    HRESULT hr = CoCreateInstance(&CLSID_CLIPPER, NULL, 1, &IID_CLIPPER, &made);
    put("clipper");
    word("create", (DWORD)hr);
    if (hr != 0) {
        put("\r\n");
        return;
    }
    word("window", (DWORD)((SETWN)table(made)[8])(made, 0, NULL));
    word("initialize", (DWORD)((CLIPINIT)table(made)[5])(made, NULL, 0));
    word("again", (DWORD)((CLIPINIT)table(made)[5])(made, NULL, 0));
    word("window", (DWORD)((SETWN)table(made)[8])(made, 0, NULL));
    word("end", release(made));
    put("\r\n");
}

static DWORD WINAPI wide(void *guid, const WORD *description, const WORD *name, void *context) {
    (void)description;
    (void)name;
    (void)context;
    word("called", guid != NULL);
    return 1;
}

static DWORD WINAPI wide_ex(void *guid, const WORD *description, const WORD *name, void *context, void *monitor) {
    (void)description;
    (void)name;
    (void)context;
    (void)monitor;
    word("called", guid != NULL);
    return 1;
}

void entry(void) {
    DWORD i;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("ddcom: start\r\n");
    put("before");
    {
        void *draw = NULL;
        word("create", (DWORD)CoCreateInstance(&CLSID_DRAW, NULL, 1, &IID_DRAW, &draw));
        put("\r\n");
    }
    CoInitialize(NULL);
    draw_of("draw", &CLSID_DRAW, &IID_DRAW, 108);
    draw_of("draw/4", &CLSID_DRAW, &IID_DRAW4, 124);
    draw_of("draw/7", &CLSID_DRAW, &IID_DRAW7, 124);
    draw_of("draw7", &CLSID_DRAW7, &IID_DRAW7, 124);
    draw_of("draw7/1", &CLSID_DRAW7, &IID_DRAW, 108);
    clipper();
    put("enumerate");
    word("hr", DirectDrawEnumerateW((void *)wide, NULL));
    word("null", DirectDrawEnumerateW(NULL, NULL));
    put("\r\n");
    for (i = 0; i < 3; i++) {
        put("enumex");
        word("hr", DirectDrawEnumerateExW((void *)wide_ex, NULL, i == 2 ? 0xffffffffu : i));
        put("\r\n");
    }
    word("null", DirectDrawEnumerateExW(NULL, NULL, 0));
    put("\r\nddcom: exit\r\n");
    ExitProcess(42);
}
