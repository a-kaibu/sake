/* WriteSource に 32bppRGB・RGBA・PRGBA と 48・64 ビット、アルファだけの絵を渡した書き出し。 */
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
#define F_SOURCE 11
#define F_COMMIT 12
#define F_METADATA 13

static const GUID BMP = {0x0af1d87e, 0xfcfe, 0x4188, {0xbd, 0xeb, 0xa7, 0x90, 0x64, 0x71, 0xcb, 0xe3}};

static unsigned char target[4096];
static void *stream, *encoder, *frame, *bag;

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

static const GUID PNG = {0x1b7cfaf4, 0x713f, 0x473c, {0xbb, 0xcd, 0x61, 0x37, 0x42, 0x5f, 0xae, 0xaf}};
static const GUID JPG = {0x19e4a5aa, 0x5662, 0x4fc5, {0xa0, 0xc0, 0x17, 0x58, 0x02, 0x8e, 0x10, 0x57}};
static const GUID *container = &BMP;

static void clear(void) {
    fill(target, 0xee, sizeof target);
}

/* 流れ・エンコーダー・枠を作る。枠は初期化の前。 */
static void opened(void) {
    stream = encoder = frame = bag = NULL;
    clear();
    CALL1(wic, NEW_STREAM, &stream);
    CALL2(stream, STREAM_FROM_MEMORY, target, sizeof target);
    CALL3(wic, ENCODER, container, NULL, &encoder);
    CALL2(encoder, ENC_INITIALIZE, stream, 2);
    CALL2(encoder, ENC_FRAME, &frame, &bag);
    SetLastError(MARK);
}

static void closed(void) {
    if (bag != NULL) {
        RELEASE(bag);
    }
    if (frame != NULL) {
        RELEASE(frame);
    }
    if (encoder != NULL) {
        RELEASE(encoder);
    }
    if (stream != NULL) {
        RELEASE(stream);
    }
    stream = encoder = frame = bag = NULL;
}

static void file(void) {
    DWORD end = position();
    bytes(" file", target, end < sizeof target ? end : 0);
}

static void finish(void) {
    called(" framecommit", CALL0(frame, F_COMMIT));
    called(" commit", CALL0(encoder, ENC_COMMIT));
    file();
    closed();
}

static void start(const char *name) {
    put(name);
    put("\r\n");
}

static unsigned char samples[1024];

static void source_written(void *source, const int *rect) {
    SetLastError(MARK);
    called(" source", CALL2(frame, F_SOURCE, source, rect));
}

/* set: 1 は大きさ (fw, fh)、2 は形式 code。 */
static void framed(DWORD set, DWORD code, DWORD fw, DWORD fh) {
    GUID format = format_of_code(code);
    opened();
    CALL1(frame, F_INITIALIZE, bag);
    if (set & 1) {
        CALL2(frame, F_SIZE, fw, fh);
    }
    if (set & 2) {
        CALL1(frame, F_FORMAT, &format);
    }
    SetLastError(MARK);
}

static void run(const char *name, void *source, DWORD which, DWORD code) {
    static const GUID *const CONTAINERS[] = {&BMP, &PNG, &JPG};
    container = CONTAINERS[which];
    start(name);
    line("container", which);
    line("to", code);
    framed(code == 0 ? 0 : 2, code, 0, 0);
    source_written(source, NULL);
    finish();
}

static const GUID RGB32 = {0xd98c6b95, 0x3efe, 0x47d6, {0xbb, 0x25, 0xeb, 0x17, 0x48, 0xab, 0x0c, 0xf1}};
static const GUID RGBA32 = {0xf5c7ad2d, 0x6a8d, 0x43dd, {0xa7, 0xa8, 0xa2, 0x99, 0x35, 0x26, 0x1a, 0xe9}};
static const GUID PRGBA32 = {0x3cc4a650, 0xa527, 0x4d37, {0xa9, 0x16, 0x31, 0x42, 0xc7, 0xeb, 0xed, 0xba}};
static const GUID ALPHA8 = {0xe6cd0116, 0xeeba, 0x4161, {0xaa, 0x85, 0x27, 0xdd, 0x9f, 0xb3, 0xa8, 0x95}};

static void every(const char *name, const GUID *format, DWORD bits) {
    static const DWORD TARGETS[] = {0, 0x0c, 0x0f};
    DWORD stride = 3 * bits / 8;
    void *source = NULL;
    DWORD i, j;
    CALL7(wic, NEW_BITMAP_MEMORY, 3, 2, format, stride, stride * 2, samples, &source);
    line(name, source != NULL);
    if (source == NULL) {
        return;
    }
    for (i = 0; i < 3; i++) {
        for (j = 0; j < (i == 2 ? 2u : 3u); j++) {
            /* 48・64 ビットの色の、形式を決めていない BMP は 64bppBGRAFixedPoint になる。 */
            if (i == 0 && j == 0 && bits > 32) {
                continue;
            }
            run(name, source, i, TARGETS[j]);
        }
    }
    RELEASE(source);
}

static void common(const char *name, DWORD code, DWORD bits) {
    GUID format = format_of_code(code);
    every(name, &format, bits);
}

void entry(void) {
    DWORD i;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    wic = factory();
    for (i = 0; i < sizeof samples; i++) {
        samples[i] = (unsigned char)(i * 53 + 7);
    }
    every("rgb32", &RGB32, 32);
    every("rgba32", &RGBA32, 32);
    every("prgba32", &PRGBA32, 32);
    every("alpha8", &ALPHA8, 8);
    common("rgb48", 0x15, 48);
    common("rgba64", 0x16, 64);
    RELEASE(wic);
    ExitProcess(42);
}
