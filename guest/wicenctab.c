/* JPEG の量子化の表とハフマン表の指定。 */
#include "wicfile.h"

IMPORT HRESULT WINAPI CreateStreamOnHGlobal(HANDLE memory, int delete_on_release, void **stream);

#define ENCODER 8
#define ENC_INITIALIZE 3
#define ENC_CONTAINER 4
#define ENC_CONTEXTS 6
#define ENC_PALETTE 7
#define ENC_THUMBNAIL 8
#define ENC_PREVIEW 9
#define ENC_FRAME 10
#define ENC_COMMIT 11
#define ENC_METADATA 12
#define F_INITIALIZE 3
#define F_SIZE 4
#define F_RESOLUTION 5
#define F_FORMAT 6
#define F_CONTEXTS 7
#define F_PALETTE 8
#define F_THUMBNAIL 9
#define F_PIXELS 10
#define F_COMMIT 12
#define F_METADATA 13

static unsigned char target[65536];
int _fltused = 1;
static void *stream;

static DWORD position(void) {
    DWORD at[2] = {0xffffffffu, 0};
    if (stream != NULL) {
        CALL4(stream, STREAM_SEEK, 0, 0, 1, at);
    }
    return at[0];
}

static void called(const char *label, HRESULT hr) {
    DWORD error = GetLastError();
    put(label);
    put(" ");
    put_hex((DWORD)hr);
    if (error != MARK) {
        put(" error=");
        put_hex(error);
    }
    put(" at=");
    put_hex(position());
    put("\r\n");
    SetLastError(MARK);
}

static GUID format_of_code(DWORD code) {
    GUID format = WIC_FORMAT(0);
    format.data4[7] = (BYTE)code;
    return format;
}

static unsigned char img[64 * 64 * 4];

typedef unsigned short wchar_t;
typedef struct { DWORD type; unsigned short vt, cf; DWORD hint; wchar_t *name; BYTE clsid[16]; } OPTION;
typedef struct { unsigned short vt, r1, r2, r3; DWORD value, high; } VAR;

IMPORT void WINAPI CoTaskMemFree(void *memory);

static const GUID JPEG_C = {0x19e4a5aa, 0x5662, 0x4fc5, {0xa0, 0xc0, 0x17, 0x58, 0x02, 0x8e, 0x10, 0x57}};

static void *made, *boxed, *picture, *backing;

static void opening(const GUID *container) {
    CALL1(wic, NEW_STREAM, &backing);
    CALL2(backing, STREAM_FROM_MEMORY, target, sizeof target);
    CALL3(wic, 8, container, NULL, &made);
    CALL2(made, 3, backing, 2);
    CALL2(made, 10, &picture, &boxed);
    SetLastError(MARK);
}

static void shutting(void) {
    RELEASE(boxed);
    RELEASE(picture);
    RELEASE(made);
    RELEASE(backing);
}

static DWORD where(void) {
    DWORD at[2] = {0, 0};
    CALL4(backing, STREAM_SEEK, 0, 0, 1, at);
    return at[0];
}

typedef struct {
    unsigned short dims, features;
    DWORD element, locks;
    void *data;
    DWORD count;
    long lower;
} ARRAY;

static int tv[130];
static unsigned char hv[300];

/* name の設定に、大きさ element の要素が count 個の配列を書き、8x8 の絵を書き出す。 */
static void tabled(const wchar_t *name, DWORD vt, DWORD element, const void *values, DWORD count, float quality, DWORD code, long lower) {
    static ARRAY array;
    OPTION options[2] = {{0}, {0}};
    VAR written[2] = {{0}, {0}};
    GUID format = format_of_code(code);
    DWORD i, seed = 1, n = 0, stride = code == 8 ? 16 : 48;
    union { float f; DWORD d; } bits;
    array.dims = 1;
    array.features = 0;
    array.element = element;
    array.locks = 0;
    array.data = (void *)values;
    array.count = count;
    array.lower = lower;
    options[n].name = (wchar_t *)name;
    written[n].vt = (unsigned short)vt;
    written[n].value = (DWORD)&array;
    n++;
    if (quality >= 0) {
        bits.f = quality;
        options[n].name = L"ImageQuality";
        written[n].vt = 4;
        written[n].value = bits.d;
        n++;
    }
    for (i = 0; i < sizeof target; i++) {
        target[i] = 0;
    }
    for (i = 0; i < stride * 16; i++) {
        seed = seed * 1103515245u + 12345u;
        img[i] = (unsigned char)(seed >> 16);
    }
    line("table", vt);
    line(" count", count);
    line(" code", code);
    opening(&JPEG_C);
    SetLastError(MARK);
    called(" write", CALL3(boxed, 4, n, options, written));
    called(" init", CALL1(picture, F_INITIALIZE, boxed));
    CALL2(picture, F_SIZE, 16, 16);
    CALL1(picture, F_FORMAT, &format);
    called(" pixels", CALL4(picture, F_PIXELS, 16, stride, stride * 16, img));
    called(" frame", CALL0(picture, F_COMMIT));
    CALL0(made, 11);
    line(" length", where());
    bytes(" file", target, where() < 4096 ? where() : 0);
    shutting();
}


static const unsigned char dc_counts[16] = {0, 2, 3, 1, 1, 1, 1, 1, 1, 1, 0, 0, 0, 0, 0, 0};
static const unsigned char ac_counts[16] = {0, 2, 1, 3, 3, 2, 4, 3, 5, 5, 4, 4, 0, 0, 1, 0x7d};

static void filled(DWORD counted, const unsigned char *counts, DWORD values) {
    DWORD i, n = 0, run, size;
    for (i = 0; i < 300; i++) {
        hv[i] = 0;
    }
    for (i = 0; i < counted; i++) {
        hv[i] = counts[i];
    }
    if (values == 12) {
        for (i = 0; i < 12; i++) {
            hv[counted + i] = (unsigned char)(11 - i);
        }
        return;
    }
    for (run = 0; run < 16; run++) {
        for (size = 0; size < 11; size++) {
            if (size != 0 || run == 0 || run == 15) {
                hv[counted + n++] = (unsigned char)((run << 4) | size);
            }
        }
    }
}

static void seen(const wchar_t *name) {
    OPTION asked = {0};
    VAR value = {0};
    HRESULT error = 0;
    ARRAY *got;
    asked.name = (wchar_t *)name;
    called(" read", CALL5(boxed, 3, 1, &asked, NULL, &value, &error));
    line("  vt", value.vt);
    if (value.vt != 0) {
        got = (ARRAY *)value.value;
        line("  pointer", got != 0);
        if (got == 0) {
            return;
        }
        line("  dims", got->dims);
        line("  features", got->features);
        line("  element", got->element);
        line("  locks", got->locks);
        line("  count", got->count);
        line("  lower", got->lower);
        line("  same", got == 0 ? 2 : got->data == (void *)tv);
        line("  first", ((DWORD *)got->data)[0]);
    }
}

static void kept(DWORD change) {
    static ARRAY array;
    OPTION options[1] = {{0}};
    VAR written[1] = {{0}};
    GUID format = format_of_code(0x0c);
    DWORD i;
    for (i = 0; i < 64; i++) {
        tv[i] = i + 1;
    }
    array.dims = 1;
    array.element = 4;
    array.data = tv;
    array.count = 64;
    options[0].name = L"Luminance";
    written[0].vt = 0x2003;
    written[0].value = (DWORD)&array;
    for (i = 0; i < sizeof target; i++) {
        target[i] = 0;
    }
    line("table", change);
    line(" count", 0);
    line(" code", 0x0c);
    opening(&JPEG_C);
    SetLastError(MARK);
    called(" write", CALL3(boxed, 4, 1, options, written));
    if (change == 1) {
        tv[0] = 200;
        array.count = 3;
    }
    if (change == 2) {
        written[0].vt = 0;
        written[0].value = 0;
        called(" clear", CALL3(boxed, 4, 1, options, written));
    }
    if (change == 3) {
        written[0].value = 0;
        called(" null", CALL3(boxed, 4, 1, options, written));
    }
    seen(L"Luminance");
    called(" init", CALL1(picture, F_INITIALIZE, boxed));
    if (change == 4) {
        tv[0] = 200;
    }
    CALL2(picture, F_SIZE, 8, 8);
    CALL1(picture, F_FORMAT, &format);
    called(" pixels", CALL4(picture, F_PIXELS, 8, 24, 192, img));
    called(" frame", CALL0(picture, F_COMMIT));
    CALL0(made, 11);
    line(" length", where());
    bytes(" file", target, where() < 4096 ? where() : 0);
    shutting();
}

/* 値の足りない表の絵を WriteSource で書く。 */
void entry(void) {
    int i;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    wic = factory();
    for (i = 0; i < 130; i++) {
        tv[i] = i + 1;
    }
    tabled(L"Luminance", 0x2003, 4, tv, 64, -1, 0x0c, 0);
    tabled(L"Chrominance", 0x2003, 4, tv, 64, -1, 0x0c, 0);
    tabled(L"Luminance", 0x2003, 4, tv, 64, 0.25f, 0x0c, 0);
    tabled(L"Luminance", 0x2003, 4, tv, 63, -1, 0x0c, 0);
    tabled(L"Luminance", 0x2003, 4, tv, 64, -1, 0x0c, 5);
    tabled(L"Luminance", 0x2002, 2, tv, 64, -1, 0x0c, 0);
    tv[0] = 0;
    tv[1] = 300;
    tv[2] = -1;
    tv[3] = 70000;
    tabled(L"Luminance", 0x2003, 4, tv, 64, 0.9f, 0x0c, 0);
    filled(12, dc_counts, 12);
    tabled(L"JpegLumaDcHuffmanTable", 0x2011, 1, hv, 24, -1, 0x0c, 0);
    tabled(L"JpegChromaDcHuffmanTable", 0x2011, 1, hv, 23, -1, 0x0c, 0);
    filled(16, ac_counts, 162);
    tabled(L"JpegChromaAcHuffmanTable", 0x2011, 1, hv, 178, -1, 0x0c, 0);
    tabled(L"JpegLumaAcHuffmanTable", 0x2011, 1, hv, 178, -1, 0x08, 0);
    kept(0);
    kept(1);
    kept(2);
    kept(3);
    ExitProcess(42);
}
