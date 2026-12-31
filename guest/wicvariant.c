/*
 * IWICMetadataQueryReader::GetMetadataByName に渡す PROPVARIANT の、呼ぶ前の種類ごとの答え。出力先の先頭 2 バイトを種類にして他を 0 にし、
 * 答え・呼んだ後の種類を出し、断った呼び出しは最後のエラーも出す。guest/wicvariant.c (32 ビット) と guest/x64wicvariant.c が同じ中身を使う。
 */
#include "row.h"

typedef __UINTPTR_TYPE__ Word;
typedef long HRESULT;
#define E_INVALIDARG_ANSWER ((HRESULT)0x80070057)
typedef unsigned short WCHAR;

IMPORT HANDLE WINAPI LoadLibraryA(LPCSTR name);
IMPORT void *WINAPI GetProcAddress(HANDLE module, LPCSTR name);

typedef HRESULT(WINAPI *CREATE)(DWORD, void **);

#define SLOT(object, index) ((*(void ***)(object))[index])
typedef HRESULT(WINAPI *M1)(void *, Word);
typedef HRESULT(WINAPI *M2)(void *, Word, Word);
typedef HRESULT(WINAPI *M4)(void *, Word, Word, Word, Word);
#define CALL1(o, i, a) ((M1)SLOT(o, i))(o, (Word)(a))
#define CALL2(o, i, a, b) ((M2)SLOT(o, i))(o, (Word)(a), (Word)(b))
#define CALL4(o, i, a, b, c, d) ((M4)SLOT(o, i))(o, (Word)(a), (Word)(b), (Word)(c), (Word)(d))

static unsigned char picture[] = {137, 80, 78, 71, 13, 10, 26, 10, 0, 0, 0, 13, 73, 72, 68, 82, 0, 0, 0, 1, 0, 0, 0, 1, 8, 3, 0, 0, 0, 40, 203, 52, 187, 0, 0, 0, 4, 103, 65, 77, 65, 0, 0, 177, 143, 11, 252, 97, 5, 0, 0, 0, 1, 115, 82, 71, 66, 1, 217, 201, 44, 127, 0, 0, 0, 6, 80, 76, 84, 69, 0, 0, 0, 255, 255, 255, 165, 217, 159, 221, 0, 0, 0, 4, 104, 73, 83, 84, 0, 7, 2, 1, 176, 72, 3, 14, 0, 0, 0, 13, 116, 69, 88, 116, 83, 111, 102, 116, 119, 97, 114, 101, 0, 115, 97, 107, 101, 177, 225, 46, 85, 0, 0, 0, 10, 73, 68, 65, 84, 120, 156, 99, 96, 0, 0, 0, 2, 0, 1, 72, 175, 164, 113, 0, 0, 0, 0, 73, 69, 78, 68, 174, 66, 96, 130};

static void say(const char *name, DWORD value) {
    add_text(name);
    add('=');
    add_number(value);
    finish();
}

static void query(void *reader, const WCHAR *name, const char *shown, DWORD kind) {
    static unsigned char variant[24];
    DWORD i, error;
    HRESULT hr;
    for (i = 0; i < 24; i++) {
        variant[i] = 0;
    }
    variant[0] = (unsigned char)kind;
    variant[1] = (unsigned char)(kind >> 8);
    SetLastError(MARK);
    hr = CALL2(reader, 5, name, variant);
    error = GetLastError();
    add_text(shown);
    add(' ');
    add_number(kind);
    add_text(" answer=");
    add_number((DWORD)hr);
    /* 断った呼び出しは最後のエラーを変えない。塊を読む呼び出しが 0 にする時としない時の条件は、ここでは照らさない。 */
    if (hr == E_INVALIDARG_ANSWER) {
        add_text(" error=");
        add_number(error);
    }
    add_text(" kind=");
    add_number(variant[0] | (DWORD)variant[1] << 8);
    add_text(" value=");
    add_number(variant[8]);
    finish();
}

/* 新しいデコーダーの最初のフレームのメタデータの読み手。 */
static void *opened(void *factory) {
    void *stream = NULL, *decoder = NULL, *frame = NULL, *reader = NULL;
    say("stream", (DWORD)CALL1(factory, 14, &stream));
    say("memory", (DWORD)CALL2(stream, 16, picture, sizeof picture));
    say("decoder", (DWORD)CALL4(factory, 4, stream, 0, 0, &decoder));
    say("frame", (DWORD)CALL2(decoder, 13, 0, &frame));
    say("reader", (DWORD)CALL1(frame, 8, &reader));
    return reader;
}

void entry(void) {
    static const DWORD kinds[] = {0, 1, 3, 8, 12, 14, 15, 30, 64, 72, 73, 0x1000, 0x1003, 0x2003, 0x4003, 0xDDDD, 0xFFFF};
    void *factory = NULL, *reader = NULL;
    HANDLE module;
    DWORD i;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("wicvariant: start\r\n");
    module = LoadLibraryA("windowscodecs.dll");
    say("factory", (DWORD)((CREATE)GetProcAddress(module, "WICCreateImagingFactory_Proxy"))(0x236, &factory));
    /* 断った呼び出しで塊を読むか。 */
    reader = opened(factory);
    query(reader, u"/tEXt/{str=none}", "first absent", 3);
    query(reader, u"/tEXt/{str=none}", "first absent", 0);
    query(reader, u"/tEXt/{str=none}", "first absent", 0);
    reader = opened(factory);
    query(reader, u"/tEXt/{str=none}", "second absent", 0);
    query(reader, u"/sRGB/RenderingIntent", "second found", 0);
    query(reader, u"/tEXt/{str=none}", "second absent", 0);
    query(reader, u"/gAMA/ImageGamma", "second found", 0);
    query(reader, u"/gAMA/ImageGamma", "second found", 0);
    reader = opened(factory);
    for (i = 0; i < sizeof kinds / sizeof *kinds; i++) {
        query(reader, u"/sRGB/RenderingIntent", "found", kinds[i]);
        query(reader, u"/tEXt/{str=none}", "absent", kinds[i]);
    }
    put("wicvariant: end\r\n");
    ExitProcess(42);
}
