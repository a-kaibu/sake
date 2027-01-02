/* GDI+ の文字の並べ方の関数の入口。表に置く読み書きは、x64 の試験が名前で呼ぶのを見られるように直に呼ぶ関数を挟む。gdipfmt.c が含む。 */
IMPORT DWORD WINAPI GdipCreateStringFormat(int flags, WORD language, GPOBJ *made);
IMPORT DWORD WINAPI GdipStringFormatGetGenericDefault(GPOBJ *made);
IMPORT DWORD WINAPI GdipStringFormatGetGenericTypographic(GPOBJ *made);
IMPORT DWORD WINAPI GdipCloneStringFormat(GPOBJ format, GPOBJ *made);
IMPORT DWORD WINAPI GdipDeleteStringFormat(GPOBJ format);
IMPORT DWORD WINAPI GdipSetStringFormatFlags(GPOBJ format, DWORD value);
IMPORT DWORD WINAPI GdipGetStringFormatFlags(GPOBJ format, DWORD *value);
IMPORT DWORD WINAPI GdipSetStringFormatAlign(GPOBJ format, DWORD value);
IMPORT DWORD WINAPI GdipGetStringFormatAlign(GPOBJ format, DWORD *value);
IMPORT DWORD WINAPI GdipSetStringFormatLineAlign(GPOBJ format, DWORD value);
IMPORT DWORD WINAPI GdipGetStringFormatLineAlign(GPOBJ format, DWORD *value);
IMPORT DWORD WINAPI GdipSetStringFormatHotkeyPrefix(GPOBJ format, DWORD value);
IMPORT DWORD WINAPI GdipGetStringFormatHotkeyPrefix(GPOBJ format, DWORD *value);
IMPORT DWORD WINAPI GdipSetStringFormatTrimming(GPOBJ format, DWORD value);
IMPORT DWORD WINAPI GdipGetStringFormatTrimming(GPOBJ format, DWORD *value);
#ifndef _WIN64
IMPORT DWORD WINAPI GdipSetStringFormatTabStops(GPOBJ format, REAL first, int count, const REAL *stops);
#else
int _fltused = 1;

IMPORT DWORD WINAPI GdipSetStringFormatTabStops(GPOBJ format, float first, int count, const REAL *stops);
static DWORD WINAPI bits_GdipSetStringFormatTabStops(GPOBJ format, REAL first, int count, const REAL *stops) {
    union {
        REAL bits;
        float value;
    } both;
    both.bits = first;
    return GdipSetStringFormatTabStops(format, both.value, count, stops);
}
#define GdipSetStringFormatTabStops bits_GdipSetStringFormatTabStops
#endif
IMPORT DWORD WINAPI GdipGetStringFormatTabStops(GPOBJ format, int count, REAL *first, REAL *stops);
IMPORT DWORD WINAPI GdipGetStringFormatTabStopCount(GPOBJ format, DWORD *count);
IMPORT DWORD WINAPI GdipSetStringFormatDigitSubstitution(GPOBJ format, WORD language, DWORD substitute);
IMPORT DWORD WINAPI GdipGetStringFormatDigitSubstitution(GPOBJ format, WORD *language, DWORD *substitute);
IMPORT DWORD WINAPI GdipSetStringFormatMeasurableCharacterRanges(GPOBJ format, int count, const RANGE *ranges);
IMPORT DWORD WINAPI GdipGetStringFormatMeasurableCharacterRangeCount(GPOBJ format, DWORD *count);

static DWORD WINAPI set_Flags(GPOBJ format, DWORD value) {
    return GdipSetStringFormatFlags(format, value);
}

static DWORD WINAPI get_Flags(GPOBJ format, DWORD *value) {
    return GdipGetStringFormatFlags(format, value);
}

static DWORD WINAPI set_Align(GPOBJ format, DWORD value) {
    return GdipSetStringFormatAlign(format, value);
}

static DWORD WINAPI get_Align(GPOBJ format, DWORD *value) {
    return GdipGetStringFormatAlign(format, value);
}

static DWORD WINAPI set_LineAlign(GPOBJ format, DWORD value) {
    return GdipSetStringFormatLineAlign(format, value);
}

static DWORD WINAPI get_LineAlign(GPOBJ format, DWORD *value) {
    return GdipGetStringFormatLineAlign(format, value);
}

static DWORD WINAPI set_HotkeyPrefix(GPOBJ format, DWORD value) {
    return GdipSetStringFormatHotkeyPrefix(format, value);
}

static DWORD WINAPI get_HotkeyPrefix(GPOBJ format, DWORD *value) {
    return GdipGetStringFormatHotkeyPrefix(format, value);
}

static DWORD WINAPI set_Trimming(GPOBJ format, DWORD value) {
    return GdipSetStringFormatTrimming(format, value);
}

static DWORD WINAPI get_Trimming(GPOBJ format, DWORD *value) {
    return GdipGetStringFormatTrimming(format, value);
}

static DWORD WINAPI get_Tabs(GPOBJ format, DWORD *count) {
    return GdipGetStringFormatTabStopCount(format, count);
}

static DWORD WINAPI get_Ranges(GPOBJ format, DWORD *count) {
    return GdipGetStringFormatMeasurableCharacterRangeCount(format, count);
}
