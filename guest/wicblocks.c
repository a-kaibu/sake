/*
 * IWICMetadataQueryReader::GetMetadataByName が最後のエラーを 0 にするのは、どの塊を読んだ時か。塊を一つだけ持つ PNG ごとに、新しい
 * デコーダーで塊を問い、無い名前を問い、それぞれの呼び出しの前後の最後のエラーを出す。続けて COM を初期化し、ファクトリの
 * 作り方 (Proxy の関数と CoCreateInstance) と解放の有無を変えて繰り返す。
 */
#include "row.h"

typedef __UINTPTR_TYPE__ Word;
typedef long HRESULT;
typedef unsigned short WCHAR;

IMPORT HANDLE WINAPI LoadLibraryA(LPCSTR name);
IMPORT void *WINAPI GetProcAddress(HANDLE module, LPCSTR name);

typedef HRESULT(WINAPI *CREATE)(DWORD, void **);
typedef HRESULT(WINAPI *INITIALIZE)(void *);
typedef HRESULT(WINAPI *CREATE_INSTANCE)(const void *, void *, DWORD, const void *, void **);
typedef DWORD(WINAPI *RELEASE_METHOD)(void *);

#define SLOT(object, index) ((*(void ***)(object))[index])
typedef HRESULT(WINAPI *M1)(void *, Word);
typedef HRESULT(WINAPI *M2)(void *, Word, Word);
typedef HRESULT(WINAPI *M4)(void *, Word, Word, Word, Word);
#define CALL1(o, i, a) ((M1)SLOT(o, i))(o, (Word)(a))
#define CALL2(o, i, a, b) ((M2)SLOT(o, i))(o, (Word)(a), (Word)(b))
#define CALL4(o, i, a, b, c, d) ((M4)SLOT(o, i))(o, (Word)(a), (Word)(b), (Word)(c), (Word)(d))

/* 一つの塊とその中の値の名前。 */
typedef struct {
    const char *name;
    const WCHAR *found;
    DWORD length;
    unsigned char data[32];
} CHUNK;

static unsigned char picture[256];
static DWORD size;

static DWORD crc(const unsigned char *bytes, DWORD count) {
    DWORD value = 0xFFFFFFFF, i, bit;
    for (i = 0; i < count; i++) {
        value ^= bytes[i];
        for (bit = 0; bit < 8; bit++) {
            value = (value >> 1) ^ (0xEDB88320 & (0 - (value & 1)));
        }
    }
    return ~value;
}

static void word(DWORD value) {
    picture[size++] = (unsigned char)(value >> 24);
    picture[size++] = (unsigned char)(value >> 16);
    picture[size++] = (unsigned char)(value >> 8);
    picture[size++] = (unsigned char)value;
}

static void chunk(const char *type, const unsigned char *data, DWORD length) {
    DWORD i, start;
    word(length);
    start = size;
    for (i = 0; i < 4; i++) {
        picture[size++] = (unsigned char)type[i];
    }
    for (i = 0; i < length; i++) {
        picture[size++] = data[i];
    }
    word(crc(picture + start, size - start));
}

/* 色の表を持つ 1x1 の PNG に、塊を一つまで足して作る。 */
static void build(const CHUNK *extra) {
    static const unsigned char signature[] = {137, 80, 78, 71, 13, 10, 26, 10};
    static const unsigned char header[] = {0, 0, 0, 1, 0, 0, 0, 1, 8, 3, 0, 0, 0};
    static const unsigned char palette[] = {0, 0, 0, 255, 255, 255};
    static const unsigned char pixels[] = {0x78, 0x9c, 0x63, 0x60, 0, 0, 0, 2, 0, 1};
    DWORD i;
    int before;
    size = 0;
    for (i = 0; i < 8; i++) {
        picture[size++] = signature[i];
    }
    chunk("IHDR", header, sizeof header);
    /* hIST と bKGD は色の表の後に置く。 */
    before = extra->name && extra->name[0] != 'h' && extra->name[0] != 'b';
    if (before) {
        chunk(extra->name, extra->data, extra->length);
    }
    chunk("PLTE", palette, sizeof palette);
    if (extra->name && !before) {
        chunk(extra->name, extra->data, extra->length);
    }
    chunk("IDAT", pixels, sizeof pixels);
    chunk("IEND", pixels, 0);
}

static void say(const char *name, DWORD value) {
    add_text(name);
    add('=');
    add_number(value);
    finish();
}

static void query(void *reader, const WCHAR *name, const char *shown, int value) {
    static unsigned char variant[24];
    DWORD i, error;
    HRESULT hr;
    for (i = 0; i < 24; i++) {
        variant[i] = 0;
    }
    SetLastError(MARK);
    hr = CALL2(reader, 5, name, value ? variant : 0);
    error = GetLastError();
    add_text(shown);
    add_text(" answer=");
    add_number((DWORD)hr);
    add_text(" error=");
    add_number(error);
    finish();
}

/* 新しいデコーダーの最初のフレームのメタデータの読み手。 */
static void *opened(void *factory) {
    void *stream = NULL, *decoder = NULL, *frame = NULL, *reader = NULL;
    CALL1(factory, 14, &stream);
    CALL2(stream, 16, picture, size);
    CALL4(factory, 4, stream, 0, 0, &decoder);
    CALL2(decoder, 13, 0, &frame);
    say("reader", (DWORD)CALL1(frame, 8, &reader));
    return reader;
}

/* 新しいデコーダーを三度作って問う。`release` なら、問うた後に読み手・フレーム・デコーダー・流れを解放する。 */
static void again(const char *shown, void *factory, const WCHAR *name, int release) {
    DWORD i, k;
    put(shown);
    put("\r\n");
    for (i = 0; i < 3; i++) {
        void *made[4] = {0, 0, 0, 0};
        CALL1(factory, 14, &made[3]);
        CALL2(made[3], 16, picture, size);
        CALL4(factory, 4, made[3], 0, 0, &made[2]);
        CALL2(made[2], 13, 0, &made[1]);
        CALL1(made[1], 8, &made[0]);
        query(made[0], name, "first", 1);
        query(made[0], name, "second", 1);
        for (k = 0; release && k < 4; k++) {
            ((RELEASE_METHOD)SLOT(made[k], 2))(made[k]);
        }
    }
}

void entry(void) {
    static const CHUNK chunks[] = {
        {0, u"/PLTE", 0, {0}},
        {"gAMA", u"/gAMA/ImageGamma", 4, {0, 0, 0xb1, 0x8f}},
        {"sRGB", u"/sRGB/RenderingIntent", 1, {1}},
        {"cHRM", u"/cHRM/WhitePointX", 32, {0, 0, 0x7a, 0x26, 0, 0, 0x80, 0x84, 0, 0, 0xfa, 0, 0, 0, 0x80, 0xe8, 0, 0, 0x75, 0x30, 0, 0, 0xea, 0x60, 0, 0, 0x3a, 0x98, 0, 0, 0x17, 0x70}},
        {"hIST", u"/hIST/Frequencies", 4, {0, 7, 2, 1}},
        {"tIME", u"/tIME/Year", 7, {7, 0xea, 12, 31, 12, 34, 56}},
        {"bKGD", u"/bKGD/BackgroundColor", 1, {1}},
        {"tEXt", u"/tEXt/{str=a}", 3, {'a', 0, 'b'}},
    };
    static const WCHAR *const missing = u"/iTXt/Keyword";
    void *factory = NULL, *reader = NULL;
    HANDLE module;
    static const unsigned char clsid[16] = {0x62, 0xf2, 0xca, 0xca, 0x70, 0x93, 0x15, 0x46, 0xa1, 0x3b, 0x9f, 0x55, 0x39, 0xda, 0x4c, 0x0a};
    static const unsigned char iid[16] = {0xa9, 0xc8, 0x5e, 0xec, 0x95, 0xc3, 0x14, 0x43, 0x9c, 0x77, 0x54, 0xd7, 0xa9, 0x35, 0xff, 0x70};
    void *made = 0;
    DWORD i;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("wicblocks: start\r\n");
    module = LoadLibraryA("windowscodecs.dll");
    say("factory", (DWORD)((CREATE)GetProcAddress(module, "WICCreateImagingFactory_Proxy"))(0x236, &factory));
    /* 読み手の DLL を読み込む呼び出しを先に済ませる。 */
    build(&chunks[0]);
    query(opened(factory), missing, "warm", 1);
    for (i = 0; i < sizeof chunks / sizeof *chunks; i++) {
        put(chunks[i].name ? chunks[i].name : "none");
        put("\r\n");
        build(&chunks[i]);
        reader = opened(factory);
        query(reader, chunks[i].found, "found", 1);
        query(reader, chunks[i].found, "found", 1);
        query(reader, missing, "missing", 1);
        reader = opened(factory);
        query(reader, missing, "missing", 1);
        query(reader, missing, "missing", 1);
        query(reader, chunks[i].found, "found", 1);
        reader = opened(factory);
        query(reader, chunks[i].found, "unasked", 0);
        query(reader, missing, "missing", 1);
    }
    /* 最後のエラーを 0 にするかが、ファクトリの作り方とオブジェクトの解放で変わるか。 */
    say("initialize", (DWORD)((INITIALIZE)GetProcAddress(LoadLibraryA("ole32.dll"), "CoInitialize"))(0));
    build(&chunks[1]);
    again("proxy released", factory, missing, 1);
    say("create", (DWORD)((CREATE_INSTANCE)GetProcAddress(LoadLibraryA("ole32.dll"), "CoCreateInstance"))(&clsid, 0, 1, &iid, &made));
    again("created released", made, missing, 1);
    again("created kept", made, missing, 0);
    again("proxy kept", factory, missing, 0);
    put("wicblocks: end\r\n");
    ExitProcess(42);
}
