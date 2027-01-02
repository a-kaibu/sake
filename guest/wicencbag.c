/* エンコーダーの絵の設定の IPropertyBag2: 並ぶ性質、読み書き、Initialize の答えと、設定どおりに書き出すファイル。 */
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

static void put_name(const wchar_t *name) {
    DWORD j;
    for (j = 0; name[j]; j++) {
        char c[2] = {(char)name[j], 0};
        put(c);
    }
}

static void shown(const VAR *value) {
    line("  vt", value->vt);
    line("  value", value->value);
    line("  high", value->high);
}

static void read_one(const wchar_t *name) {
    OPTION option = {0};
    VAR value = {0, 0x1111, 0x2222, 0x3333, 0x44444444u, 0x55555555u};
    HRESULT errors = 0x66666666;
    option.name = (wchar_t *)name;
    put("read ");
    put_name(name);
    put("\r\n");
    called(" hr", CALL5(boxed, 3, 1, &option, NULL, &value, &errors));
    line("  errors", errors);
    shown(&value);
}

static void listing(const char *title, const GUID *container) {
    DWORD count = 0xcccccccc, got = 0xcccccccc, i;
    OPTION options[24];
    put(title);
    put("\r\n");
    opening(container);
    called(" count-null", CALL1(boxed, 5, NULL));
    called(" count", CALL1(boxed, 5, &count));
    line("  n", count);
    called(" info", CALL4(boxed, 6, 0, count, options, &got));
    line("  got", got);
    for (i = 0; i < count; i++) {
        put("option ");
        put_name(options[i].name);
        put("\r\n");
        line(" type", options[i].type);
        line(" vt", options[i].vt);
        line(" cf", options[i].cf);
        line(" hint", options[i].hint);
        bytes(" clsid", options[i].clsid, 16);
        read_one(options[i].name);
        CoTaskMemFree(options[i].name);
    }
    got = 0xcccccccc;
    called(" info-beyond", CALL4(boxed, 6, count, 1, options, &got));
    line("  got", got);
    got = 0xcccccccc;
    called(" info-none", CALL4(boxed, 6, 0, 0, options, &got));
    line("  got", got);
    got = 0xcccccccc;
    called(" info-over", CALL4(boxed, 6, 1, 20, options, &got));
    line("  got", got);
    got = 0xcccccccc;
    called(" info-null-got", CALL4(boxed, 6, 0, 1, options, NULL));
    called(" info-null", CALL4(boxed, 6, 0, 1, NULL, &got));
    read_one(L"NoSuchOption");
    read_one(L"imagequality");
    called(" read-none", CALL5(boxed, 3, 0, NULL, NULL, NULL, NULL));
    shutting();
}

static void body_of(DWORD code) {
    GUID format = format_of_code(code);
    DWORD i;
    for (i = 0; i < 24 * 24; i++) {
        img[i] = (unsigned char)(i * 37 + (i >> 3));
    }
    CALL2(picture, F_SIZE, 16, 8);
    CALL1(picture, F_FORMAT, &format);
}

static void emitted(void) {
    CALL4(picture, F_PIXELS, 8, 48, 48 * 8, img);
    CALL0(picture, F_COMMIT);
    CALL0(made, 11);
}

static void written(void) {
    DWORD at[2] = {0, 0};
    CALL4(backing, STREAM_SEEK, 0, 0, 1, at);
    line(" length", at[0]);
    bytes(" file", target, at[0] < 4096 ? at[0] : 0);
}

static DWORD marker(unsigned char which) {
    DWORD i;
    for (i = 0; i + 1 < 2048; i++) {
        if (target[i] == 0xff && target[i + 1] == which) {
            return i;
        }
    }
    return 0;
}

static void write_one(const GUID *container, const wchar_t *name, unsigned short vt, DWORD low, DWORD high, DWORD code) {
    OPTION option = {0};
    VAR value = {0, 0, 0, 0, 0, 0};
    DWORD i;
    option.name = (wchar_t *)name;
    value.vt = vt;
    value.value = low;
    value.high = high;
    put("write ");
    put_name(name);
    put("\r\n");
    line(" vt", vt);
    line(" low", low);
    line(" high", high);
    for (i = 0; i < 4096; i++) {
        target[i] = 0;
    }
    opening(container);
    called(" write", CALL3(boxed, 4, 1, &option, &value));
    read_one(name);
    called(" initialize", CALL1(picture, F_INITIALIZE, boxed));
    body_of(code);
    emitted();
    if (container == &JPEG_C) {
        line(" app0", marker(0xe0));
        bytes(" dqt", target + marker(0xdb), 71);
        bytes(" sof", target + marker(0xc0), 19);
        written();
    } else {
        written();
    }
    shutting();
}

static DWORD bits(float f) {
    union { float f; DWORD d; } u;
    u.f = f;
    return u.d;
}

static void sequences(void) {
    OPTION two[2] = {{0}, {0}};
    VAR values[2] = {{0}, {0}};
    void *other_picture, *other_box;
    two[0].name = (wchar_t *)L"ImageQuality";
    values[0].vt = 4;
    values[0].value = bits(0.5f);
    two[1].name = (wchar_t *)L"NoSuchOption";
    values[1].vt = 3;
    put("partial\r\n");
    opening(&JPEG_C);
    called(" write", CALL3(boxed, 4, 2, two, values));
    read_one(L"ImageQuality");
    two[1] = two[0];
    values[1] = values[0];
    two[0].name = (wchar_t *)L"NoSuchOption";
    values[0].vt = 3;
    values[1].value = bits(0.25f);
    called(" write", CALL3(boxed, 4, 2, two, values));
    read_one(L"ImageQuality");
    values[1].value = bits(2.0f);
    called(" write-out-of-range", CALL3(boxed, 4, 1, &two[1], &values[1]));
    read_one(L"ImageQuality");
    called(" initialize", CALL1(picture, F_INITIALIZE, boxed));
    called(" initialize-again", CALL1(picture, F_INITIALIZE, boxed));
    values[1].value = bits(0.75f);
    called(" write-after", CALL3(boxed, 4, 1, &two[1], &values[1]));
    read_one(L"ImageQuality");
    called(" write-none", CALL3(boxed, 4, 0, NULL, NULL));
    called(" initialize-again", CALL1(picture, F_INITIALIZE, boxed));
    body_of(0x0c);
    emitted();
    bytes(" dqt", target + marker(0xdb), 71);
    shutting();
    put("null-bag\r\n");
    opening(&JPEG_C);
    CALL3(boxed, 4, 1, &two[1], &values[1]);
    SetLastError(MARK);
    called(" initialize", CALL1(picture, F_INITIALIZE, NULL));
    body_of(0x0c);
    emitted();
    bytes(" dqt", target + marker(0xdb), 71);
    shutting();
    put("other-bag\r\n");
    opening(&PNG_C);
    CALL3(wic, 8, &JPEG_C, NULL, &other_picture);
    {
        void *encoder2 = other_picture, *memory = NULL;
        CALL1(wic, NEW_STREAM, &memory);
        CALL2(memory, STREAM_FROM_MEMORY, target + 2048, 1024);
        CALL2(encoder2, 3, memory, 2);
        CALL2(encoder2, 10, &other_picture, &other_box);
        SetLastError(MARK);
        called(" initialize", CALL1(picture, F_INITIALIZE, other_box));
        called(" initialize-jpeg", CALL1(other_picture, F_INITIALIZE, boxed));
    }
    shutting();
}

static void more(void) {
    OPTION two[2] = {{0}, {0}};
    VAR values[2] = {{0}, {0}};
    void *second = NULL, *memory = NULL, *frame2 = NULL, *bag2 = NULL;
    two[0].name = (wchar_t *)L"ImageQuality";
    values[0].vt = 3;
    two[1].name = (wchar_t *)L"JpegYCrCbSubsampling";
    values[1].vt = 17;
    values[1].value = 3;
    put("wrong-type-first\r\n");
    opening(&JPEG_C);
    called(" write", CALL3(boxed, 4, 2, two, values));
    read_one(L"JpegYCrCbSubsampling");
    called(" write-null-options", CALL3(boxed, 4, 1, NULL, values));
    called(" write-null-values", CALL3(boxed, 4, 1, two, NULL));
    shutting();
    put("same-kind\r\n");
    opening(&JPEG_C);
    CALL3(wic, 8, &JPEG_C, NULL, &second);
    CALL1(wic, NEW_STREAM, &memory);
    CALL2(memory, STREAM_FROM_MEMORY, target + 2048, 1024);
    CALL2(second, 3, memory, 2);
    CALL2(second, 10, &frame2, &bag2);
    CALL3(bag2, 4, 1, two + 1, values + 1);
    SetLastError(MARK);
    called(" initialize", CALL1(picture, F_INITIALIZE, bag2));
    body_of(0x0c);
    emitted();
    bytes(" sof", target + marker(0xc0), 19);
    shutting();
}

void entry(void) {
    static const float q[] = {0.004f, 0.025f, 0.125f, 0.505f, 0.895f, 0.995f, 1.0000001f, -0.0f, -0.001f, 1.0f, 0.9f};
    DWORD i;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    wic = factory();
    listing("jpeg", &JPEG_C);
    listing("png", &PNG_C);
    listing("bmp", &BMP_C);
    for (i = 0; i < sizeof q / sizeof *q; i++) {
        write_one(&JPEG_C, L"ImageQuality", 4, bits(q[i]), 0, 0x0c);
    }
    write_one(&JPEG_C, L"ImageQuality", 4, 0x7fc00000, 0, 0x0c);
    write_one(&JPEG_C, L"ImageQuality", 5, 0, 0x3fe00000, 0x0c);
    write_one(&JPEG_C, L"ImageQuality", 3, 1, 0, 0x0c);
    write_one(&JPEG_C, L"ImageQuality", 0, 0, 0, 0x0c);
    write_one(&JPEG_C, L"ImageQuality", 4, 0x3f000000, 0, 0x08);
    for (i = 0; i <= 8; i++) {
        write_one(&JPEG_C, L"BitmapTransform", 17, i, 0, 0x0c);
    }
    write_one(&JPEG_C, L"BitmapTransform", 3, 1, 0, 0x0c);
    for (i = 0; i <= 5; i++) {
        write_one(&JPEG_C, L"JpegYCrCbSubsampling", 17, i, 0, 0x0c);
    }
    write_one(&JPEG_C, L"JpegYCrCbSubsampling", 3, 1, 0, 0x0c);
    write_one(&JPEG_C, L"JpegYCrCbSubsampling", 17, 3, 0, 0x08);
    write_one(&JPEG_C, L"SuppressApp0", 11, 0, 0, 0x0c);
    write_one(&JPEG_C, L"SuppressApp0", 11, 0xffff, 0, 0x0c);
    write_one(&JPEG_C, L"SuppressApp0", 11, 1, 0, 0x0c);
    write_one(&JPEG_C, L"SuppressApp0", 3, 1, 0, 0x0c);
    write_one(&PNG_C, L"InterlaceOption", 11, 0, 0, 0x0c);
    write_one(&PNG_C, L"FilterOption", 17, 0, 0, 0x0c);
    write_one(&PNG_C, L"FilterOption", 17, 7, 0, 0x0c);
    write_one(&PNG_C, L"ImageQuality", 4, 0, 0, 0x0c);
    write_one(&BMP_C, L"EnableV5Header32bppBGRA", 11, 0, 0, 0x0f);
    write_one(&BMP_C, L"EnableV5Header32bppBGRA", 11, 0xffff, 0, 0x0c);
    sequences();
    more();
    ExitProcess(42);
}
