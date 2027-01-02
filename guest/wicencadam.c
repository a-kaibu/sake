/* PNG の飛び越しの書き出しの時期と、フィルターと組み合わせたファイル。 */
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

static unsigned char img[300 * 300 * 3];

typedef unsigned short wchar_t;
typedef struct { DWORD type; unsigned short vt, cf; DWORD hint; wchar_t *name; BYTE clsid[16]; } OPTION;
typedef struct { unsigned short vt, r1, r2, r3; DWORD value, high; } VAR;

IMPORT void WINAPI CoTaskMemFree(void *memory);

static const GUID PNG_C = {0x1b7cfaf4, 0x713f, 0x473c, {0xbb, 0xcd, 0x61, 0x37, 0x42, 0x5f, 0xae, 0xaf}};
static const GUID BMP_C = {0x0af1d87e, 0xfcfe, 0x4188, {0xbd, 0xeb, 0xa7, 0x90, 0x64, 0x71, 0xcb, 0xe3}};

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

static unsigned char big[1 << 20];

static void large(DWORD w, DWORD h, DWORD step) {
    GUID format = format_of_code(0x0c);
    OPTION option = {0};
    VAR value = {11, 0, 0, 0, 0xffff, 0};
    DWORD stride = w * 3, i, y, seed = 1;
    option.name = L"InterlaceOption";
    line("large", (w << 16) | h);
    line(" step", step);
    for (i = 0; i < stride * h; i++) {
        seed = seed * 1103515245u + 12345u;
        img[i] = (unsigned char)(seed >> 16);
    }
    CALL1(wic, NEW_STREAM, &backing);
    CALL2(backing, STREAM_FROM_MEMORY, big, sizeof big);
    CALL3(wic, 8, &PNG_C, NULL, &made);
    CALL2(made, 3, backing, 2);
    CALL2(made, 10, &picture, &boxed);
    CALL3(boxed, 4, 1, &option, &value);
    CALL1(picture, F_INITIALIZE, boxed);
    CALL2(picture, F_SIZE, w, h);
    CALL1(picture, F_FORMAT, &format);
    for (y = 0; y < h; y += step) {
        DWORD lines = h - y < step ? h - y : step;
        CALL4(picture, F_PIXELS, lines, stride, stride * lines, img + y * stride);
        line(" pixels", where());
    }
    CALL0(picture, F_COMMIT);
    line(" framecommit", where());
    CALL0(made, 11);
    line(" commit", where());
    for (i = 0, seed = 0; i < where(); i++) {
        seed = seed * 31u + big[i];
    }
    line(" checksum", seed);
    shutting();
}

static void small(const GUID *container, const wchar_t *name, unsigned short vt, DWORD low, DWORD filter, DWORD code) {
    OPTION options[2] = {{0}, {0}};
    VAR values[2] = {{0}, {0}};
    GUID format = format_of_code(code);
    DWORD at, i, count = filter ? 2 : 1;
    options[0].name = (wchar_t *)name;
    values[0].vt = vt;
    values[0].value = low;
    options[1].name = L"FilterOption";
    values[1].vt = 17;
    values[1].value = filter;
    line("small", low);
    line(" filter", filter);
    for (i = 0; i < 4096; i++) {
        target[i] = 0;
        img[i] = (unsigned char)((i % 48) * 3 + i / 48 * 7 + ((i * i) >> 6));
    }
    opening(container);
    called(" write", CALL3(boxed, 4, count, options, values));
    called(" initialize", CALL1(picture, F_INITIALIZE, boxed));
    CALL2(picture, F_SIZE, 16, 8);
    CALL1(picture, F_FORMAT, &format);
    SetLastError(MARK);
    called(" pixels", CALL4(picture, F_PIXELS, 8, 64, 512, img));
    CALL0(picture, F_COMMIT);
    CALL0(made, 11);
    at = where();
    line(" length", at);
    bytes(" file", target, at < 2048 ? at : 0);
    shutting();
}

void entry(void) {
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    wic = factory();
    small(&PNG_C, L"InterlaceOption", 11, 0xffff, 5, 0x0c);
    small(&PNG_C, L"InterlaceOption", 11, 0xffff, 1, 0x0c);
    small(&BMP_C, L"EnableV5Header32bppBGRA", 11, 1, 0, 0x0f);
    large(300, 300, 7);
    ExitProcess(42);
}
