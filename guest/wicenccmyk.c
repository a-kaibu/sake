/* CMYK の JPEG の書き出し (Adobe の YCCK)。 */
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

static DWORD bare, dense;
static void cmyk(DWORD w, DWORD h, DWORD pattern, DWORD sampling, float quality, DWORD code) {
    GUID format = format_of_code(code);
    OPTION options[2] = {{0}, {0}};
    VAR values[2] = {{0}, {0}};
    DWORD stride = w * 4, i, seed = 1, count = 0;
    union { float f; DWORD d; } bits;
    if (sampling != 0) {
        options[count].name = L"JpegYCrCbSubsampling";
        values[count].vt = 17;
        values[count].value = sampling;
        count++;
    }
    if (quality >= 0) {
        bits.f = quality;
        options[count].name = L"ImageQuality";
        values[count].vt = 4;
        values[count].value = bits.d;
        count++;
    }
    if (bare) {
        options[count].name = L"SuppressApp0";
        values[count].vt = 11;
        values[count].value = 0xffff;
        count++;
    }
    for (i = 0; i < sizeof target; i++) {
        target[i] = 0;
    }
    for (i = 0; i < stride * h; i++) {
        seed = seed * 1103515245u + 12345u;
        img[i] = (unsigned char)(pattern == 0 ? (i % 4) * 60 + 20 : pattern == 1 ? (i % stride) * 2 + i / stride * 3 : seed >> 16);
    }
    line("cmyk", (w << 16) | h);
    line(" pattern", pattern);
    line(" sampling", sampling);
    line(" code", code);
    opening(&JPEG_C);
    if (count) {
        CALL3(boxed, 4, count, options, values);
    }
    CALL1(picture, F_INITIALIZE, boxed);
    CALL2(picture, F_SIZE, w, h);
    CALL1(picture, F_FORMAT, &format);
    if (dense) {
        union { double d; DWORD w[2]; } x, y;
        x.d = 120.0;
        y.d = 300.0;
        CALL4(picture, F_RESOLUTION, x.w[0], x.w[1], y.w[0], y.w[1]);
    }
    called(" pixels", CALL4(picture, F_PIXELS, h, stride, stride * h, img));
    CALL0(picture, F_COMMIT);
    CALL0(made, 11);
    line(" length", where());
    bytes(" file", target, where() < 4096 ? where() : 0);
    shutting();
}

static const GUID *cmyk_format(void) {
    static GUID format;
    format = format_of_code(0x1c);
    return &format;
}

/* CMYK の絵を源にした WriteSource と、その 90 度の回転。 */
static void sourced(DWORD w, DWORD h, DWORD turn) {
    void *bitmap = NULL;
    GUID format = *cmyk_format();
    OPTION options[1] = {{0}};
    VAR values[1] = {{0}};
    DWORD stride = w * 4, i, seed = 1;
    for (i = 0; i < sizeof target; i++) {
        target[i] = 0;
    }
    for (i = 0; i < stride * h; i++) {
        seed = seed * 1103515245u + 12345u;
        img[i] = (unsigned char)(seed >> 16);
    }
    line("sourced", (w << 16) | h);
    line(" turn", turn);
    called(" bitmap", CALL7(wic, 20, w, h, &format, stride, stride * h, img, &bitmap));
    opening(&JPEG_C);
    options[0].name = L"BitmapTransform";
    values[0].vt = 17;
    values[0].value = turn;
    CALL3(boxed, 4, 1, options, values);
    CALL1(picture, F_INITIALIZE, boxed);
    CALL1(picture, F_FORMAT, &format);
    called(" source", CALL2(picture, 11, bitmap, NULL));
    called(" frame", CALL0(picture, F_COMMIT));
    CALL0(made, 11);
    line(" length", where());
    bytes(" file", target, where() < 4096 ? where() : 0);
    shutting();
    CALL0(bitmap, 2);
}

void entry(void) {
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    wic = factory();
    cmyk(8, 8, 0, 0, -1, 0x1c);
    cmyk(16, 16, 1, 0, -1, 0x1c);
    cmyk(13, 9, 2, 3, -1, 0x1c);
    cmyk(17, 9, 2, 0, 0.5f, 0x1c);
    bare = 1;
    dense = 1;
    cmyk(8, 8, 2, 0, -1, 0x1c);
    sourced(9, 5, 4);
    sourced(9, 5, 1);
    ExitProcess(42);
}
