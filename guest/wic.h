/* WIC (windowscodecs.dll) のゲストの共通の宣言。オブジェクトは COM のポインタのまま void * で持ち、メソッドは vtable の番号で
 * 呼ぶ (番号は wincodec.h の宣言の順)。引数は全て 32 ビットの語なので、語の数だけが違う型で呼ぶ。double は 2 語で渡す。 */
#ifndef SAKE_GUEST_WIC_H
#define SAKE_GUEST_WIC_H

#include "out.h"
#include "user.h"
#include "ddraw.h"

#define MARK 1234u
#define FILL ((void *)0xCCCCCCCCu)
#define FILLED 0xCCCCCCCCu

typedef HRESULT(WINAPI *M0)(void *);
typedef HRESULT(WINAPI *M1)(void *, DWORD);
typedef HRESULT(WINAPI *M2)(void *, DWORD, DWORD);
typedef HRESULT(WINAPI *M3)(void *, DWORD, DWORD, DWORD);
typedef HRESULT(WINAPI *M4)(void *, DWORD, DWORD, DWORD, DWORD);
typedef HRESULT(WINAPI *M5)(void *, DWORD, DWORD, DWORD, DWORD, DWORD);
typedef HRESULT(WINAPI *M6)(void *, DWORD, DWORD, DWORD, DWORD, DWORD, DWORD);
typedef HRESULT(WINAPI *M7)(void *, DWORD, DWORD, DWORD, DWORD, DWORD, DWORD, DWORD);

#define SLOT(object, index) ((*(void ***)(object))[index])
#define CALL0(o, i) ((M0)SLOT(o, i))(o)
#define CALL1(o, i, a) ((M1)SLOT(o, i))(o, (DWORD)(a))
#define CALL2(o, i, a, b) ((M2)SLOT(o, i))(o, (DWORD)(a), (DWORD)(b))
#define CALL3(o, i, a, b, c) ((M3)SLOT(o, i))(o, (DWORD)(a), (DWORD)(b), (DWORD)(c))
#define CALL4(o, i, a, b, c, d) ((M4)SLOT(o, i))(o, (DWORD)(a), (DWORD)(b), (DWORD)(c), (DWORD)(d))
#define CALL5(o, i, a, b, c, d, e) ((M5)SLOT(o, i))(o, (DWORD)(a), (DWORD)(b), (DWORD)(c), (DWORD)(d), (DWORD)(e))
#define CALL6(o, i, a, b, c, d, e, f) \
    ((M6)SLOT(o, i))(o, (DWORD)(a), (DWORD)(b), (DWORD)(c), (DWORD)(d), (DWORD)(e), (DWORD)(f))
#define CALL7(o, i, a, b, c, d, e, f, g) \
    ((M7)SLOT(o, i))(o, (DWORD)(a), (DWORD)(b), (DWORD)(c), (DWORD)(d), (DWORD)(e), (DWORD)(f), (DWORD)(g))

/* IUnknown */
#define QUERY(o, iid, got) CALL2(o, 0, iid, got)
/* 参照の数を返す。捨てる呼び出しもあるので、キャストの式になるマクロにしない。 */
__attribute__((unused)) static DWORD ADDREF(void *object) {
    return (DWORD)CALL0(object, 1);
}
__attribute__((unused)) static DWORD RELEASE(void *object) {
    return (DWORD)CALL0(object, 2);
}
/* IWICImagingFactory */
#define DECODER_FILE 3
#define DECODER_STREAM 4
#define NEW_COMPONENT_INFO 6
#define NEW_PALETTE 9
#define NEW_CONVERTER 10
#define NEW_SCALER 11
#define NEW_CLIPPER 12
#define NEW_FLIP 13
#define NEW_STREAM 14
#define NEW_BITMAP 17
#define NEW_BITMAP_SOURCE 18
#define NEW_BITMAP_RECT 19
#define NEW_BITMAP_MEMORY 20
/* IWICBitmapSource とそれを継ぐもの */
#define GET_SIZE 3
#define GET_FORMAT 4
#define GET_RESOLUTION 5
#define COPY_PALETTE 6
#define COPY_PIXELS 7
#define INITIALIZE 8
#define CAN_CONVERT 9
#define LOCK 8
#define SET_PALETTE 9
#define SET_RESOLUTION 10
/* IWICBitmapDecoder */
#define DECODER_CAPABILITY 3
#define DECODER_INITIALIZE 4
#define DECODER_CONTAINER 5
#define DECODER_INFO 6
#define DECODER_PALETTE 7
#define DECODER_METADATA 8
#define DECODER_PREVIEW 9
#define DECODER_CONTEXTS 10
#define DECODER_THUMBNAIL 11
#define DECODER_COUNT 12
#define DECODER_FRAME 13
/* IWICBitmapFrameDecode */
#define FRAME_METADATA 8
#define FRAME_CONTEXTS 9
#define FRAME_THUMBNAIL 10
/* IWICStream (IStream の後) */
#define STREAM_READ 3
#define STREAM_WRITE 4
#define STREAM_SEEK 5
#define STREAM_SET_SIZE 6
#define STREAM_COPY_TO 7
#define STREAM_COMMIT 8
#define STREAM_REVERT 9
#define STREAM_LOCK 10
#define STREAM_UNLOCK 11
#define STREAM_STAT 12
#define STREAM_CLONE 13
#define STREAM_FROM_STREAM 14
#define STREAM_FROM_FILE 15
#define STREAM_FROM_MEMORY 16
#define STREAM_FROM_REGION 17
/* IWICBitmapLock */
#define LOCK_SIZE 3
#define LOCK_STRIDE 4
#define LOCK_DATA 5
#define LOCK_FORMAT 6
/* IWICPalette */
#define PALETTE_PREDEFINED 3
#define PALETTE_CUSTOM 4
#define PALETTE_BITMAP 5
#define PALETTE_PALETTE 6
#define PALETTE_TYPE 7
#define PALETTE_COUNT 8
#define PALETTE_COLORS 9
#define PALETTE_BW 10
#define PALETTE_GRAY 11
#define PALETTE_ALPHA 12

#define WIC_FORMAT(last) \
    { 0x6fddc324, 0x4e03, 0x4bfe, { 0xb1, 0x85, 0x3d, 0x77, 0x76, 0x8d, 0xc9, last } }

__attribute__((unused)) static const GUID CLSID_WIC1 = {0xcacaf262, 0x9370, 0x4615, {0xa1, 0x3b, 0x9f, 0x55, 0x39, 0xda, 0x4c, 0x0a}};
__attribute__((unused)) static const GUID CLSID_WIC2 = {0x317d06e8, 0x5f24, 0x433d, {0xbd, 0xf7, 0x79, 0xce, 0x68, 0xd8, 0xab, 0xc2}};
__attribute__((unused)) static const GUID IID_UNKNOWN = {0x00000000, 0x0000, 0x0000, {0xc0, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x46}};
__attribute__((unused)) static const GUID IID_WICFACTORY = {0xec5ec8a9, 0xc395, 0x4314, {0x9c, 0x77, 0x54, 0xd7, 0xa9, 0x35, 0xff, 0x70}};
__attribute__((unused)) static const GUID IID_FACTORY2 = {0x7b816b45, 0x1996, 0x4476, {0xb1, 0x32, 0xde, 0x9e, 0x24, 0x7c, 0x8a, 0xf0}};
__attribute__((unused)) static const GUID IID_COMPONENTS = {0x412d0c3a, 0x9650, 0x44fa, {0xaf, 0x5b, 0xdd, 0x2a, 0x06, 0xc8, 0xe8, 0xfb}};
__attribute__((unused)) static const GUID IID_SOURCE = {0x00000120, 0xa8f2, 0x4877, {0xba, 0x0a, 0xfd, 0x2b, 0x66, 0x45, 0xfb, 0x94}};
__attribute__((unused)) static const GUID IID_BITMAP = {0x00000121, 0xa8f2, 0x4877, {0xba, 0x0a, 0xfd, 0x2b, 0x66, 0x45, 0xfb, 0x94}};
__attribute__((unused)) static const GUID IID_LOCK = {0x00000123, 0xa8f2, 0x4877, {0xba, 0x0a, 0xfd, 0x2b, 0x66, 0x45, 0xfb, 0x94}};
__attribute__((unused)) static const GUID IID_CONVERTER = {0x00000301, 0xa8f2, 0x4877, {0xba, 0x0a, 0xfd, 0x2b, 0x66, 0x45, 0xfb, 0x94}};
__attribute__((unused)) static const GUID IID_SCALER = {0x00000302, 0xa8f2, 0x4877, {0xba, 0x0a, 0xfd, 0x2b, 0x66, 0x45, 0xfb, 0x94}};
__attribute__((unused)) static const GUID IID_WICPALETTE = {0x00000040, 0xa8f2, 0x4877, {0xba, 0x0a, 0xfd, 0x2b, 0x66, 0x45, 0xfb, 0x94}};
__attribute__((unused)) static const GUID IID_WICCLIPPER = {0xe4fbcf03, 0x223d, 0x4e81, {0x93, 0x33, 0xd6, 0x35, 0x55, 0x6d, 0xd1, 0xb5}};
__attribute__((unused)) static const GUID IID_FLIP = {0x5009834f, 0x2d6a, 0x41ce, {0x9e, 0x1b, 0x17, 0xc5, 0xaf, 0xf7, 0xa7, 0x82}};

/* 形式の表 (名前・GUID・1 画素のビット数)。19 番からは索引の形式。 */
typedef struct {
    const char *name;
    GUID guid;
    DWORD bits;
} FORMAT;
#define FORMATS 23
#define FIRST_INDEXED 19
__attribute__((unused)) static const FORMAT formats[FORMATS] = {
    {"bw", WIC_FORMAT(0x05), 1},
    {"gray2", WIC_FORMAT(0x06), 2},
    {"gray4", WIC_FORMAT(0x07), 4},
    {"gray8", WIC_FORMAT(0x08), 8},
    {"gray16", WIC_FORMAT(0x0b), 16},
    {"bgr555", WIC_FORMAT(0x09), 16},
    {"bgr565", WIC_FORMAT(0x0a), 16},
    {"bgr24", WIC_FORMAT(0x0c), 24},
    {"rgb24", WIC_FORMAT(0x0d), 24},
    {"bgr32", WIC_FORMAT(0x0e), 32},
    {"bgra", WIC_FORMAT(0x0f), 32},
    {"pbgra", WIC_FORMAT(0x10), 32},
    {"rgb32", {0xd98c6b95, 0x3efe, 0x47d6, {0xbb, 0x25, 0xeb, 0x17, 0x48, 0xab, 0x0c, 0xf1}}, 32},
    {"rgba", {0xf5c7ad2d, 0x6a8d, 0x43dd, {0xa7, 0xa8, 0xa2, 0x99, 0x35, 0x26, 0x1a, 0xe9}}, 32},
    {"prgba", {0x3cc4a650, 0xa527, 0x4d37, {0xa9, 0x16, 0x31, 0x42, 0xc7, 0xeb, 0xed, 0xba}}, 32},
    {"rgb48", WIC_FORMAT(0x15), 48},
    {"rgba64", WIC_FORMAT(0x16), 64},
    {"cmyk", WIC_FORMAT(0x1c), 32},
    {"alpha8", {0xe6cd0116, 0xeeba, 0x4161, {0xaa, 0x85, 0x27, 0xdd, 0x9f, 0xb3, 0xa8, 0x95}}, 8},
    {"idx1", WIC_FORMAT(0x01), 1},
    {"idx2", WIC_FORMAT(0x02), 2},
    {"idx4", WIC_FORMAT(0x03), 4},
    {"idx8", WIC_FORMAT(0x04), 8},
};
#define F_BW 0
#define F_GRAY8 3
#define F_GRAY16 4
#define F_BGR565 6
#define F_BGR24 7
#define F_BGRA 10
#define F_PBGRA 11
#define F_RGBA64 16
#define F_CMYK 17
#define F_IDX2 20
#define F_IDX4 21
#define F_IDX8 22

typedef struct {
    int x, y, w, h;
} WICRECT;

IMPORT HRESULT WINAPI CoInitialize(LPVOID reserved);
IMPORT void WINAPI CoUninitialize(void);
IMPORT HRESULT WINAPI CoCreateInstance(const GUID *clsid, void *outer, DWORD context, const GUID *iid, void **object);

/* 結果と、呼び出しの後の最後のエラー (呼ぶ前の MARK のままなら書かない)。 */
static inline HRESULT show(const char *name, HRESULT hr) {
    DWORD error = GetLastError();
    put(name);
    put("=");
    put_hex((DWORD)hr);
    if (error != MARK) {
        put(" error=");
        put_hex(error);
    }
    put("\r\n");
    SetLastError(MARK);
    return hr;
}

/* 出力先に置かれたもの: 0 は NULL、1 は何かのポインタ、2 は書かれていない (FILL のまま)。 */
static inline DWORD placed(void *object) {
    return object == NULL ? 0u : (object == FILL ? 2u : 1u);
}

static inline int same_guid(const GUID *a, const GUID *b) {
    const unsigned char *x = (const unsigned char *)a, *y = (const unsigned char *)b;
    int i;
    for (i = 0; i < 16; i++) {
        if (x[i] != y[i]) {
            return 0;
        }
    }
    return 1;
}

static inline void put_format(const GUID *guid) {
    int i;
    for (i = 0; i < FORMATS; i++) {
        if (same_guid(guid, &formats[i].guid)) {
            put(formats[i].name);
            return;
        }
    }
    put_hex(((const DWORD *)guid)[0]);
    put_hex(((const DWORD *)guid)[1]);
    put_hex(((const DWORD *)guid)[2]);
    put_hex(((const DWORD *)guid)[3]);
}

static inline void put_byte(unsigned char value) {
    char digits[3];
    digits[0] = "0123456789abcdef"[value >> 4];
    digits[1] = "0123456789abcdef"[value & 15];
    digits[2] = 0;
    put(digits);
}

static inline void bytes(const char *name, const void *data, DWORD count) {
    DWORD i;
    put(name);
    put("=");
    for (i = 0; i < count; i++) {
        put_byte(((const unsigned char *)data)[i]);
    }
    put("\r\n");
}

static inline void fill(void *data, unsigned char value, DWORD count) {
    DWORD i;
    for (i = 0; i < count; i++) {
        ((volatile unsigned char *)data)[i] = value;
    }
}

/* 今の参照の数 (AddRef して Release した答え)。 */
static inline DWORD references(void *object) {
    ADDREF(object);
    return RELEASE(object);
}

/* IWICBitmapSource の大きさ・形式・解像度 (double の上下の語)。 */
static inline void describe(const char *name, void *source) {
    DWORD w = FILLED, h = FILLED;
    DWORD dpi[4] = {FILLED, FILLED, FILLED, FILLED};
    GUID format;
    fill(&format, 0xcc, 16);
    put(name);
    put("\r\n");
    show("  size", CALL2(source, GET_SIZE, &w, &h));
    line("  w", w);
    line("  h", h);
    show("  format", CALL1(source, GET_FORMAT, &format));
    put("  is=");
    put_format(&format);
    put("\r\n");
    show("  resolution", CALL2(source, GET_RESOLUTION, &dpi[0], &dpi[2]));
    line("  x.low", dpi[0]);
    line("  x.high", dpi[1]);
    line("  y.low", dpi[2]);
    line("  y.high", dpi[3]);
}

/* 照会の表の IID。 */
__attribute__((unused)) static const struct {
    const char *name;
    const GUID *iid;
} wic_faces[] = {
    {"unknown", &IID_UNKNOWN},     {"factory", &IID_WICFACTORY},   {"factory2", &IID_FACTORY2},
    {"components", &IID_COMPONENTS}, {"source", &IID_SOURCE},   {"bitmap", &IID_BITMAP},
    {"converter", &IID_CONVERTER}, {"scaler", &IID_SCALER},     {"clipper", &IID_WICCLIPPER},
    {"flip", &IID_FLIP},           {"palette", &IID_WICPALETTE},   {"lock", &IID_LOCK},
};

/* object への照会の表: 答え、置かれたもの、object と同じポインタか、増えた参照の数。 */
static inline void ask(const char *name, void *object) {
    DWORD i;
    put(name);
    put("\r\n");
    line("  references", references(object));
    for (i = 0; i < sizeof wic_faces / sizeof *wic_faces; i++) {
        void *got = FILL;
        HRESULT hr = QUERY(object, wic_faces[i].iid, &got);
        put("  ");
        put(wic_faces[i].name);
        put("=");
        put_hex((DWORD)hr);
        put(" out=");
        put_hex(placed(got));
        put(" same=");
        put_hex(got == object);
        if (hr == 0) {
            put(" references=");
            put_hex(references(object));
            RELEASE(got);
        }
        put(" error=");
        put_hex(GetLastError());
        put("\r\n");
        SetLastError(MARK);
    }
}

/* WIC の工場 (COM を初期化してから作る)。 */
static inline void *factory(void) {
    void *made = NULL;
    CoInitialize(NULL);
    CoCreateInstance(&CLSID_WIC1, NULL, 1, &IID_WICFACTORY, &made);
    SetLastError(MARK);
    return made;
}

#endif
