/* PNG の FilterOption の設定で書いたファイル。 */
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

static const GUID PNG_C = {0x1b7cfaf4, 0x713f, 0x473c, {0xbb, 0xcd, 0x61, 0x37, 0x42, 0x5f, 0xae, 0xaf}};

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

static void put_name(const wchar_t *name) {
    DWORD j;
    for (j = 0; name[j]; j++) {
        char c[2] = {(char)name[j], 0};
        put(c);
    }
}

static void run(const GUID *container, const wchar_t *name, unsigned short vt, DWORD low, DWORD code, DWORD w, DWORD h, DWORD bits, DWORD step) {
    OPTION option = {0};
    VAR value = {0, 0, 0, 0, 0, 0};
    GUID format = format_of_code(code);
    DWORD at[2] = {0, 0}, stride = (w * bits + 7) / 8, i, y;
    option.name = (wchar_t *)name;
    value.vt = vt;
    value.value = low;
    put("case ");
    put_name(name);
    put("\r\n");
    line(" value", low);
    line(" code", code);
    line(" size", (w << 16) | h);
    line(" step", step);
    for (i = 0; i < sizeof target; i++) {
        target[i] = 0;
    }
    for (i = 0; i < sizeof img; i++) {
        img[i] = (unsigned char)((i % (stride ? stride : 1)) * 3 + i / (stride ? stride : 1) * 7 + ((i * i) >> 6));
    }
    opening(container);
    called(" write", CALL3(boxed, 4, 1, &option, &value));
    called(" initialize", CALL1(picture, F_INITIALIZE, boxed));
    CALL2(picture, F_SIZE, w, h);
    CALL1(picture, F_FORMAT, &format);
    SetLastError(MARK);
    for (y = 0; y < h; y += step) {
        DWORD lines = h - y < step ? h - y : step;
        called(" pixels", CALL4(picture, F_PIXELS, lines, stride, stride * lines, img + y * stride));
    }
    called(" framecommit", CALL0(picture, F_COMMIT));
    called(" commit", CALL0(made, 11));
    CALL4(backing, STREAM_SEEK, 0, 0, 1, at);
    line(" length", at[0]);
    bytes(" file", target, at[0] < 2048 ? at[0] : 0);
    shutting();
}

void entry(void) {
    DWORD v;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    wic = factory();
    for (v = 0; v <= 6; v++) {
        run(&PNG_C, L"FilterOption", 17, v, 0x0c, 16, 8, 24, 8);
    }
    for (v = 1; v <= 6; v++) {
        run(&PNG_C, L"FilterOption", 17, v, 0x08, 9, 5, 8, 5);
        run(&PNG_C, L"FilterOption", 17, v, 0x05, 17, 3, 1, 3);
    }
    ExitProcess(42);
}
