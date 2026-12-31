/*
 * x64 の IWICMetadataQueryReader::GetMetadataByName の PROPVARIANT (24 バイト) の測定。出力先を 0xDD で埋め、書かれた所を全部出す。
 * 番地を持つ値は、番地の代わりに指す先の中身を出す。
 */
#include "row.h"

typedef unsigned long long U64;
typedef long HRESULT;
typedef unsigned short WCHAR;

IMPORT HANDLE WINAPI LoadLibraryA(LPCSTR name);
IMPORT void *WINAPI GetProcAddress(HANDLE module, LPCSTR name);

typedef HRESULT(WINAPI *CREATE)(DWORD, void **);

#define SLOT(object, index) ((*(void ***)(object))[index])
typedef HRESULT(WINAPI *M1)(void *, U64);
typedef HRESULT(WINAPI *M2)(void *, U64, U64);
typedef HRESULT(WINAPI *M4)(void *, U64, U64, U64, U64);
#define CALL1(o, i, a) ((M1)SLOT(o, i))(o, (U64)(a))
#define CALL2(o, i, a, b) ((M2)SLOT(o, i))(o, (U64)(a), (U64)(b))
#define CALL4(o, i, a, b, c, d) ((M4)SLOT(o, i))(o, (U64)(a), (U64)(b), (U64)(c), (U64)(d))

static unsigned char picture[] = {137, 80, 78, 71, 13, 10, 26, 10, 0, 0, 0, 13, 73, 72, 68, 82, 0, 0, 0, 1, 0, 0, 0, 1, 8, 3, 0, 0, 0, 40, 203, 52, 187, 0, 0, 0, 4, 103, 65, 77, 65, 0, 0, 177, 143, 11, 252, 97, 5, 0, 0, 0, 1, 115, 82, 71, 66, 1, 217, 201, 44, 127, 0, 0, 0, 6, 80, 76, 84, 69, 0, 0, 0, 255, 255, 255, 165, 217, 159, 221, 0, 0, 0, 4, 104, 73, 83, 84, 0, 7, 2, 1, 176, 72, 3, 14, 0, 0, 0, 13, 116, 69, 88, 116, 83, 111, 102, 116, 119, 97, 114, 101, 0, 115, 97, 107, 101, 177, 225, 46, 85, 0, 0, 0, 10, 73, 68, 65, 84, 120, 156, 99, 96, 0, 0, 0, 2, 0, 1, 72, 175, 164, 113, 0, 0, 0, 0, 73, 69, 78, 68, 174, 66, 96, 130};

static void say(const char *name, DWORD value) {
    add_text(name);
    add('=');
    add_number(value);
    finish();
}

static void bytes(const unsigned char *data, DWORD size) {
    DWORD i;
    for (i = 0; i < size; i++) {
        add(' ');
        add_hex(data[i], 2);
    }
}

static void query(void *reader, const char *text) {
    static WCHAR name[64];
    unsigned char variant[24];
    DWORD i, kind, count;
    HRESULT hr;
    const unsigned char *held;
    for (i = 0; text[i] != 0; i++) {
        name[i] = (WCHAR)text[i];
    }
    name[i] = 0;
    /* 種類は VT_EMPTY にして、他を 0xDD で埋める (種類が 0xDDDD のままだと実機は E_INVALIDARG で何も書かない)。 */
    for (i = 0; i < 24; i++) {
        variant[i] = i < 2 ? 0 : 0xDD;
    }
    hr = CALL2(reader, 5, name, variant);
    add_text(text);
    add('=');
    add_number((DWORD)hr);
    if (hr != 0) {
        bytes(variant, 24);
        finish();
        return;
    }
    kind = variant[0] | (DWORD)variant[1] << 8;
    add_text(" head");
    bytes(variant, 8);
    if (kind == 30) {
        held = *(const unsigned char **)&variant[8];
        add_text(" text ");
        add_text((const char *)held);
        add_text(" rest");
        bytes(&variant[16], 8);
    } else if (kind == 13) {
        add_text(" object rest");
        bytes(&variant[16], 8);
    } else if (kind == 65 || (kind & 0x1000) != 0) {
        count = *(const DWORD *)&variant[8];
        held = *(const unsigned char **)&variant[16];
        add_text(" count ");
        add_number(count);
        add_text(" pad");
        bytes(&variant[12], 4);
        add_text(" data");
        bytes(held, count * ((kind & 0xfff) == 18 ? 2 : 1));
    } else {
        add_text(" value");
        bytes(&variant[8], 16);
    }
    finish();
}

void entry(void) {
    void *factory = NULL, *stream = NULL, *decoder = NULL, *frame = NULL, *reader = NULL;
    HANDLE module;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("x64wicmeta: start\r\n");
    module = LoadLibraryA("windowscodecs.dll");
    say("factory", (DWORD)((CREATE)GetProcAddress(module, "WICCreateImagingFactory_Proxy"))(0x236, &factory));
    say("stream", (DWORD)CALL1(factory, 14, &stream));
    say("memory", (DWORD)CALL2(stream, 16, picture, sizeof picture));
    say("decoder", (DWORD)CALL4(factory, 4, stream, 0, 0, &decoder));
    say("frame", (DWORD)CALL2(decoder, 13, 0, &frame));
    say("reader", (DWORD)CALL1(frame, 8, &reader));
    query(reader, "/gAMA/ImageGamma");
    query(reader, "/sRGB/RenderingIntent");
    query(reader, "/hIST/Frequencies");
    query(reader, "/tEXt/{str=Software}");
    query(reader, "/tEXt");
    query(reader, "/tEXt/{str=none}");
    put("x64wicmeta: end\r\n");
    ExitProcess(42);
}
