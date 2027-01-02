/* libjpeg の受けないハフマン表の絵。 */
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

static unsigned char hv[300];

/* name の設定に、大きさ element の要素が count 個の配列を書き、8x8 の絵を書き出す。 */

static void bad(DWORD lines, DWORD slot) {
    static ARRAY array;
    OPTION options[1] = {{0}};
    VAR written[1] = {{0}};
    GUID format = format_of_code(0x0c);
    DWORD i;
    for (i = 0; i < sizeof target; i++) {
        target[i] = 0;
    }
    array.dims = 1;
    array.element = 1;
    array.data = hv;
    array.count = 24;
    options[0].name = L"JpegLumaDcHuffmanTable";
    written[0].vt = 0x2011;
    written[0].value = (DWORD)&array;
    line("table", lines);
    line(" count", slot);
    line(" code", 0x0c);
    opening(&JPEG_C);
    CALL3(boxed, 4, 1, options, written);
    CALL1(picture, F_INITIALIZE, boxed);
    CALL2(picture, F_SIZE, 16, 32);
    CALL1(picture, F_FORMAT, &format);
    SetLastError(MARK);
    called(" first", CALL4(picture, F_PIXELS, lines, 48, 48 * lines, img));
    called(" again", CALL4(picture, F_PIXELS, lines, 48, 48 * lines, img));
    called(" frame", CALL0(picture, F_COMMIT));
    called(" encoder", CALL0(made, 11));
    line(" length", where());
    bytes(" file", target, where() < 4096 ? where() : 0);
    shutting();
}

static void full(DWORD one, DWORD two, DWORD values) {
    DWORD i;
    for (i = 0; i < 300; i++) {
        hv[i] = 0;
    }
    hv[0] = (unsigned char)one;
    hv[1] = (unsigned char)two;
    for (i = 0; i < values; i++) {
        hv[12 + i] = (unsigned char)i;
    }
}

/* 値の足りない表の絵を WriteSource で書く。 */
static void sourced(void) {
    static ARRAY array;
    OPTION options[1] = {{0}};
    VAR written[1] = {{0}};
    GUID format = format_of_code(0x0c);
    void *bitmap = NULL;
    DWORD i;
    for (i = 0; i < sizeof target; i++) {
        target[i] = 0;
    }
    array.dims = 1;
    array.element = 1;
    array.data = hv;
    array.count = 24;
    options[0].name = L"JpegLumaDcHuffmanTable";
    written[0].vt = 0x2011;
    written[0].value = (DWORD)&array;
    line("sourced", 0);
    CALL7(wic, 20, 16, 16, &format, 48, 768, img, &bitmap);
    opening(&JPEG_C);
    CALL3(boxed, 4, 1, options, written);
    CALL1(picture, F_INITIALIZE, boxed);
    CALL1(picture, F_FORMAT, &format);
    SetLastError(MARK);
    called(" source", CALL2(picture, 11, bitmap, NULL));
    called(" again", CALL2(picture, 11, bitmap, NULL));
    called(" frame", CALL0(picture, F_COMMIT));
    called(" encoder", CALL0(made, 11));
    line(" length", where());
    shutting();
    CALL0(bitmap, 2);
}

/* 値の無い交流の表は、行が MCU に満たない間は書けるか。 */
static void empty(DWORD lines) {
    static ARRAY array;
    OPTION options[1] = {{0}};
    VAR written[1] = {{0}};
    GUID format = format_of_code(0x0c);
    DWORD i;
    for (i = 0; i < 300; i++) {
        hv[i] = 0;
    }
    array.dims = 1;
    array.element = 1;
    array.data = hv;
    array.count = 178;
    options[0].name = L"JpegLumaAcHuffmanTable";
    written[0].vt = 0x2011;
    written[0].value = (DWORD)&array;
    line("empty", lines);
    opening(&JPEG_C);
    CALL3(boxed, 4, 1, options, written);
    CALL1(picture, F_INITIALIZE, boxed);
    CALL2(picture, F_SIZE, 16, 32);
    CALL1(picture, F_FORMAT, &format);
    SetLastError(MARK);
    called(" first", CALL4(picture, F_PIXELS, lines, 48, 48 * lines, img));
    called(" frame", CALL0(picture, F_COMMIT));
    shutting();
}

void entry(void) {
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    wic = factory();
    full(1, 2, 3);
    bad(4, 0);
    full(1, 1, 2);
    bad(4, 0);
    bad(16, 0);
    full(0, 0, 0);
    bad(4, 0);
    empty(4);
    empty(16);
    full(2, 0, 2);
    sourced();
    ExitProcess(42);
}
