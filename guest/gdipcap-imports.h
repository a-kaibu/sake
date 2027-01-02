/* 線の端の関数のうち REAL を値で受けるものの入口。x64 では REAL が XMM レジスタで渡るので、ビット列を float として渡す関数を挟む。gdipcap.c はこの名前を関数の番地にもする。 */
#ifndef _WIN64
IMPORT DWORD WINAPI GdipCreateCustomLineCap(GPOBJ fill, GPOBJ stroke, int base, REAL inset, GPOBJ *made);
IMPORT DWORD WINAPI GdipSetCustomLineCapBaseInset(GPOBJ cap, REAL inset);
IMPORT DWORD WINAPI GdipSetCustomLineCapWidthScale(GPOBJ cap, REAL scale);
IMPORT DWORD WINAPI GdipCreateAdjustableArrowCap(REAL height, REAL width, BOOL filled, GPOBJ *made);
IMPORT DWORD WINAPI GdipSetAdjustableArrowCapHeight(GPOBJ cap, REAL height);
IMPORT DWORD WINAPI GdipSetAdjustableArrowCapWidth(GPOBJ cap, REAL width);
IMPORT DWORD WINAPI GdipSetAdjustableArrowCapMiddleInset(GPOBJ cap, REAL inset);
#else
int _fltused = 1;

static inline float as_float(REAL bits) {
    union {
        REAL bits;
        float value;
    } both;
    both.bits = bits;
    return both.value;
}

IMPORT DWORD WINAPI GdipCreateCustomLineCap(GPOBJ fill, GPOBJ stroke, int base, float inset, GPOBJ *made);
static DWORD WINAPI bits_GdipCreateCustomLineCap(GPOBJ fill, GPOBJ stroke, int base, REAL inset, GPOBJ *made) {
    return GdipCreateCustomLineCap(fill, stroke, base, as_float(inset), made);
}
#define GdipCreateCustomLineCap bits_GdipCreateCustomLineCap

IMPORT DWORD WINAPI GdipSetCustomLineCapBaseInset(GPOBJ cap, float inset);
static DWORD WINAPI bits_GdipSetCustomLineCapBaseInset(GPOBJ cap, REAL inset) {
    return GdipSetCustomLineCapBaseInset(cap, as_float(inset));
}
#define GdipSetCustomLineCapBaseInset bits_GdipSetCustomLineCapBaseInset

IMPORT DWORD WINAPI GdipSetCustomLineCapWidthScale(GPOBJ cap, float scale);
static DWORD WINAPI bits_GdipSetCustomLineCapWidthScale(GPOBJ cap, REAL scale) {
    return GdipSetCustomLineCapWidthScale(cap, as_float(scale));
}
#define GdipSetCustomLineCapWidthScale bits_GdipSetCustomLineCapWidthScale

IMPORT DWORD WINAPI GdipCreateAdjustableArrowCap(float height, float width, BOOL filled, GPOBJ *made);
static DWORD WINAPI bits_GdipCreateAdjustableArrowCap(REAL height, REAL width, BOOL filled, GPOBJ *made) {
    return GdipCreateAdjustableArrowCap(as_float(height), as_float(width), filled, made);
}
#define GdipCreateAdjustableArrowCap bits_GdipCreateAdjustableArrowCap

IMPORT DWORD WINAPI GdipSetAdjustableArrowCapHeight(GPOBJ cap, float height);
static DWORD WINAPI bits_GdipSetAdjustableArrowCapHeight(GPOBJ cap, REAL height) {
    return GdipSetAdjustableArrowCapHeight(cap, as_float(height));
}
#define GdipSetAdjustableArrowCapHeight bits_GdipSetAdjustableArrowCapHeight

IMPORT DWORD WINAPI GdipSetAdjustableArrowCapWidth(GPOBJ cap, float width);
static DWORD WINAPI bits_GdipSetAdjustableArrowCapWidth(GPOBJ cap, REAL width) {
    return GdipSetAdjustableArrowCapWidth(cap, as_float(width));
}
#define GdipSetAdjustableArrowCapWidth bits_GdipSetAdjustableArrowCapWidth

IMPORT DWORD WINAPI GdipSetAdjustableArrowCapMiddleInset(GPOBJ cap, float inset);
static DWORD WINAPI bits_GdipSetAdjustableArrowCapMiddleInset(GPOBJ cap, REAL inset) {
    return GdipSetAdjustableArrowCapMiddleInset(cap, as_float(inset));
}
#define GdipSetAdjustableArrowCapMiddleInset bits_GdipSetAdjustableArrowCapMiddleInset
#endif
