/*
 * x64 の windowscodecs.dll の、COM でない関数と、物を作る方法の測定。作った物のポインタは 8 バイト書かれる (出力先を 0xDD で
 * 埋めておき、上の半分まで書かれたかを出す)。ポインタの値は実行ごとに変わるので出さない。
 */
#include "row.h"

typedef unsigned long long U64;
typedef long HRESULT;
typedef unsigned short WCHAR;
typedef struct {
    unsigned char bytes[16];
} GUID;

IMPORT HANDLE WINAPI CreateFileMappingW(HANDLE file, void *security, DWORD protect, DWORD high, DWORD low, const WCHAR *name);

IMPORT HANDLE WINAPI LoadLibraryA(LPCSTR name);
IMPORT void *WINAPI GetProcAddress(HANDLE module, LPCSTR name);

typedef HRESULT(WINAPI *CREATE)(DWORD, void **);
typedef HRESULT(WINAPI *CONVERT)(const GUID *, void *, void **);
typedef HRESULT(WINAPI *TO_NAME)(const GUID *, DWORD, WCHAR *, DWORD *);
typedef HRESULT(WINAPI *TO_GUID)(const WCHAR *, GUID *);
typedef HRESULT(WINAPI *SECTION)(DWORD, DWORD, const GUID *, HANDLE, DWORD, DWORD, void **);
typedef HRESULT(WINAPI *SECTION_EX)(DWORD, DWORD, const GUID *, HANDLE, DWORD, DWORD, DWORD, void **);

#define SLOT(object, index) ((*(void ***)(object))[index])
typedef HRESULT(WINAPI *M0)(void *);
typedef HRESULT(WINAPI *M1)(void *, U64);
typedef HRESULT(WINAPI *M2)(void *, U64, U64);
typedef HRESULT(WINAPI *M3)(void *, U64, U64, U64);
typedef HRESULT(WINAPI *M4)(void *, U64, U64, U64, U64);
typedef HRESULT(WINAPI *M5)(void *, U64, U64, U64, U64, U64);
#define CALL0(o, i) ((M0)SLOT(o, i))(o)
#define CALL1(o, i, a) ((M1)SLOT(o, i))(o, (U64)(a))
#define CALL2(o, i, a, b) ((M2)SLOT(o, i))(o, (U64)(a), (U64)(b))
#define CALL3(o, i, a, b, c) ((M3)SLOT(o, i))(o, (U64)(a), (U64)(b), (U64)(c))
#define CALL4(o, i, a, b, c, d) ((M4)SLOT(o, i))(o, (U64)(a), (U64)(b), (U64)(c), (U64)(d))
#define CALL5(o, i, a, b, c, d, e) ((M5)SLOT(o, i))(o, (U64)(a), (U64)(b), (U64)(c), (U64)(d), (U64)(e))

#define EMPTY ((void *)0xDDDDDDDDDDDDDDDDull)

static const GUID bgra = {{0x24, 0xc3, 0xdd, 0x6f, 0x03, 0x4e, 0xfe, 0x4b, 0xb1, 0x85, 0x3d, 0x77, 0x76, 0x8d, 0xc9, 0x0f}};
static const GUID rgba = {{0x2d, 0xad, 0xc7, 0xf5, 0x8d, 0x6a, 0xdd, 0x43, 0xa7, 0xa8, 0xa2, 0x99, 0x35, 0x26, 0x1a, 0xe9}};
static const GUID unknown = {{0, 0, 0, 0, 0, 0, 0, 0, 0xc0, 0, 0, 0, 0, 0, 0, 0x46}};

static void say(const char *name, DWORD value) {
    add_text(name);
    add('=');
    add_number(value);
    finish();
}

/* 出力先に 8 バイト書かれたら 2、下の 4 バイトだけなら 1、何も書かれなければ 0、NULL なら 3。 */
static DWORD placed(const void *made) {
    U64 value = (U64)made;
    if (value == 0) {
        return 3;
    }
    if (value == (U64)EMPTY) {
        return 0;
    }
    return (value >> 32) == 0xDDDDDDDDu ? 1 : 2;
}

static void show(const char *name, HRESULT result, const void *made) {
    add_text(name);
    add('=');
    add_number((DWORD)result);
    add_text(" out=");
    add_number(placed(made));
    finish();
}

static void dump(const char *name, const unsigned char *data, DWORD size) {
    DWORD i;
    add_text(name);
    add(':');
    for (i = 0; i < size; i++) {
        add(' ');
        add_hex(data[i], 2);
    }
    finish();
}

void entry(void) {
    static unsigned char pixels[16] = {1, 2, 3, 255, 4, 5, 6, 128, 7, 8, 9, 0, 10, 11, 12, 255};
    static unsigned char room[64];
    static WCHAR name[32];
    void *factory = EMPTY, *bitmap = EMPTY, *lock = EMPTY, *made = EMPTY, *stream = EMPTY, *palette = EMPTY, *converter = EMPTY;
    void *data = EMPTY;
    HANDLE module;
    DWORD width = 0, height = 0, size = 0, stride = 0, needed = 0;
    GUID format, found;
    HRESULT hr;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("x64wicmake: start\r\n");
    module = LoadLibraryA("windowscodecs.dll");
    hr = ((CREATE)GetProcAddress(module, "WICCreateImagingFactory_Proxy"))(0x236, &factory);
    show("factory", hr, factory);
    hr = ((CREATE)GetProcAddress(module, "WICCreateImagingFactory_Proxy"))(0x236, NULL);
    show("null", hr, factory);
    hr = CALL2(factory, 0, &unknown, &made);
    show("query", hr, made);
    made = EMPTY;
    hr = CALL1(factory, 9, &palette);
    show("palette", hr, palette);
    hr = CALL1(factory, 10, &converter);
    show("converter", hr, converter);
    hr = CALL1(factory, 11, &made);
    show("scaler", hr, made);
    made = EMPTY;
    hr = CALL1(factory, 12, &made);
    show("clipper", hr, made);
    made = EMPTY;
    hr = CALL1(factory, 13, &made);
    show("flip", hr, made);
    made = EMPTY;
    hr = CALL1(factory, 14, &stream);
    show("stream", hr, stream);
    hr = CALL5(factory, 17, 2, 2, &bgra, 2, &made);
    show("bitmap", hr, made);
    hr = ((HRESULT(WINAPI *)(void *, DWORD, DWORD, const GUID *, DWORD, DWORD, unsigned char *, void **))SLOT(factory, 20))(factory, 2, 2, &bgra, 8, 16, pixels, &bitmap);
    show("memory", hr, bitmap);
    say("size", (DWORD)CALL2(bitmap, 3, &width, &height));
    say("width", width);
    say("height", height);
    say("format", (DWORD)CALL1(bitmap, 4, &format));
    dump("guid", format.bytes, 16);
    hr = CALL3(bitmap, 8, 0, 1, &lock);
    show("lock", hr, lock);
    say("lock size", (DWORD)CALL2(lock, 3, &width, &height));
    say("stride", (DWORD)CALL1(lock, 4, &stride));
    say("stride value", stride);
    hr = CALL2(lock, 5, &size, &data);
    show("data", hr, data);
    say("data size", size);
    dump("first", data, 4);
    CALL0(lock, 2);
    made = EMPTY;
    hr = ((HRESULT(WINAPI *)(void *, void *, DWORD, void **))SLOT(factory, 18))(factory, bitmap, 2, &made);
    show("source", hr, made);
    made = EMPTY;
    hr = ((HRESULT(WINAPI *)(void *, void *, DWORD, DWORD, DWORD, DWORD, void **))SLOT(factory, 19))(factory, bitmap, 0, 0, 1, 2, &made);
    show("part", hr, made);
    made = EMPTY;
    hr = ((CONVERT)GetProcAddress(module, "WICConvertBitmapSource"))(&rgba, bitmap, &made);
    show("convert", hr, made);
    say("pixels", (DWORD)CALL4(made, 7, 0, 8, 16, room));
    dump("converted", room, 16);
    say("guid to name", (DWORD)((TO_NAME)GetProcAddress(module, "WICMapGuidToShortName"))(&bgra, 32, name, &needed));
    say("needed", needed);
    say("name to guid", (DWORD)((TO_GUID)GetProcAddress(module, "WICMapShortNameToGuid"))(u"png", &found));
    dump("png", found.bytes, 16);
    say("png to name", (DWORD)((TO_NAME)GetProcAddress(module, "WICMapGuidToShortName"))(&found, 32, name, &needed));
    say("needed", needed);
    dump("name", (const unsigned char *)name, 8);
    needed = 0;
    say("schema", (DWORD)((HRESULT(WINAPI *)(const GUID *, const WCHAR *, DWORD, WCHAR *, DWORD *))GetProcAddress(module, "WICMapSchemaToName"))(
                      &found, u"http://ns.adobe.com/xap/1.0/", 32, name, &needed));
    say("needed", needed);
    {
        HANDLE section = CreateFileMappingW((HANDLE)(long long)-1, NULL, 4, 0, 4096, NULL);
        made = EMPTY;
        hr = ((SECTION)GetProcAddress(module, "WICCreateBitmapFromSection"))(2, 2, &bgra, section, 8, 0, &made);
        show("section", hr, made);
        made = EMPTY;
        hr = ((SECTION_EX)GetProcAddress(module, "WICCreateBitmapFromSectionEx"))(2, 2, &bgra, section, 8, 0, 1, &made);
        show("section ex", hr, made);
    }
    put("x64wicmake: end\r\n");
    ExitProcess(42);
}
