/*
 * oleaut32 の VariantChangeTypeEx (英語) の、数の VARIANT から全ての種類への変換。書き方は guest/varchange.h。
 *
 * - i.T.V: 種類 T (整数・BOOL・エラー) の値 V。float.V・double.H:L・money.H:L: 4・5・6 のビット。
 * - kinds.T: 種類 T (0 から 48、VT_ARRAY・VT_BYREF の付いたもの) の 7 から種類 3 と 8 と自分へ。
 * - to.T: 3 の 7 から種類 T へ。
 */
#include "varchange.h"

static void whole(DWORD type, DWORD low, DWORD high) {
    VARIANT value;
    set_variant(&value, type, low, high);
    add_text("i.");
    add_number(type);
    add('.');
    if (high != 0) {
        add_number(high);
        add(':');
    }
    add_number(low);
    all_changed(&value, 0);
    finish();
}

static void real(const char *label, DWORD type, DWORD high, DWORD low) {
    VARIANT value;
    set_variant(&value, type, low, high);
    add_text(label);
    if (type != 4) {
        add_number(high);
        add(':');
    }
    add_hex(low, 8);
    all_changed(&value, 0);
    finish();
}

void entry(void) {
    static const DWORD WHOLE[] = {0, 1, 7, 0x7F, 0x80, 0xFF, 0x100, 0x7FFF, 0x8000, 0xFFFF, 0x10000, 0x7FFFFFFF, 0x80000000, 0xFFFF8000, 0xFFFF7FFF, 0xFFFFFF80, 0xFFFFFF7F, 0xFFFFFFFF};
    static const unsigned char SMALL[] = {2, 3, 10, 11, 16, 17, 18, 19, 22, 23};
    static const DWORD LONG[][2] = {{0, 0}, {0, 5}, {0, 0x80000000}, {0, 0xFFFFFFFF}, {1, 0}, {0x7FFFFFFF, 0xFFFFFFFF}, {0x80000000, 0}, {0xFFFFFFFF, 0xFFFFFFFF}, {0xFFFFFFFF, 0x80000000}, {0xFFFFFFFF, 0x7FFFFFFF}, {0x346DC, 0x5D638865}, {0x346DC, 0x5D638866}, {0x20000000, 1}, {0x38D7E, 0xA4C68000}, {0x2386F2, 0x6FC10000}};
    static const DWORD FLOATS[] = {0, 0x80000000, 0x3F800000, 0x3F000000, 0x3FC00000, 0x40200000, 0xBF000000, 0xBFC00000, 0x3DCCCCCD, 0x3EAAAAAB, 0x42FF0000, 0x437F8000, 0x46FFFF00, 0x477FFF80, 0x4B189680, 0x4B18967F, 0x4CBEBC20, 0x4F000000, 0x4F800000, 0xCF000000, 0x7F7FFFFF, 0x00000001, 0x38D1B717, 0x3727C5AC, 0x7F800000, 0xFF800000, 0x7FC00000, 0x5D5E0B6B, 0x6CECB8F2, 0x70800000};
    static const DWORD DOUBLES[][2] = {{0, 0}, {0x80000000, 0}, {0x3FF00000, 0}, {0x3FE00000, 0}, {0x3FF80000, 0}, {0x40040000, 0}, {0xBFE00000, 0}, {0xBFF80000, 0}, {0xC0040000, 0}, {0x3FB99999, 0x9999999A}, {0x3FD55555, 0x55555555}, {0x405FE000, 0}, {0x405FDFFF, 0xFFFFFFFF}, {0xC0601000, 0}, {0xC0601FFF, 0xFFFFFFFF}, {0x406FF000, 0}, {0x40DFFFE0, 0}, {0xC0E00010, 0}, {0x40EFFFF0, 0}, {0x41DFFFFF, 0xFFDFFFFF}, {0x41DFFFFF, 0xFFE00000}, {0xC1E00000, 0x00100000}, {0xC1E00000, 0x00080000}, {0x41EFFFFF, 0xFFF00000}, {0x43DFFFFF, 0xFFFFFFFF}, {0x43E00000, 0}, {0xC3E00000, 0}, {0x43EFFFFF, 0xFFFFFFFF}, {0x43F00000, 0}, {0x40FE240C, 0x9FBE76C9}, {0x430C6BF5, 0x26340000}, {0x4341C379, 0x37E08000}, {0x44B52D02, 0xC7E14AF6}, {0x46293E59, 0x39A08CEA}, {0x45EFFFFF, 0xFFFFFFFF}, {0x7FEFFFFF, 0xFFFFFFFF}, {0, 1}, {0x3F1A36E2, 0xEB1C432D}, {0x3EE4F8B5, 0x88E368F1}, {0x3A029E53, 0x9A1CEE4C}, {0x39A0C6F7, 0xA0B5ED8D}, {0x47EFFFFF, 0xE0000000}, {0x47EFFFFF, 0xF0000000}, {0x7FF00000, 0}, {0xFFF00000, 0}, {0x7FF80000, 0}, {0xFFF80000, 0}, {0x40E5BAC0, 0x80000000}, {0x4146924F, 0xFFFFF000}, {0x41469250, 0}, {0xC1241040, 0}, {0xC1241042, 0}, {0x3F40624D, 0xD2F1A9FC}, {0x3F0A36E2, 0xEB1C432D}, {0x3EFA36E2, 0xEB1C432D}, {0x3F23A92A, 0x30553261}, {0x4059FFFF, 0xFFFFFFFF}, {0x3FEFFFFF, 0xFFFFFFFF}};
    static const DWORD MONEY[][2] = {{0, 0}, {0, 1}, {0, 10}, {0, 5000}, {0, 15000}, {0, 25000}, {0, 10000}, {0, 12345}, {0, 123400}, {0xFFFFFFFF, 0xFFFFEC78}, {0xFFFFFFFF, 0xFFFFC568}, {0xFFFFFFFF, 0xFFFFFFFF}, {0x7FFFFFFF, 0xFFFFFFFF}, {0x80000000, 0}, {0, 1274999}, {0, 1275000}, {0x1387, 0xFFFFEC77}, {0x1387, 0xFFFFEC78}, {0xFFFFEC78, 0}, {2, 0x4CB016EA}};
    static const DWORD FLAGS[] = {0x1000, 0x2000, 0x4000, 0x8000};
    VARIANT value;
    long number = 7;
    DWORD i;
    DWORD k;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("varnumber: start\r\n");
    set_variant(&value, 0, 5, 6);
    add_text("empty");
    all_changed(&value, 0);
    changed(&value, 0, 0);
    changed(&value, 0, 1);
    finish();
    set_variant(&value, 1, 5, 6);
    add_text("null");
    all_changed(&value, 0);
    changed(&value, 0, 0);
    changed(&value, 0, 1);
    finish();
    for (k = 0; k < sizeof SMALL; k++) {
        for (i = 0; i < sizeof WHOLE / sizeof WHOLE[0]; i++) {
            if ((SMALL[k] == 16 || SMALL[k] == 17) && WHOLE[i] > 0xFF) {
                continue;
            }
            if ((SMALL[k] == 2 || SMALL[k] == 11 || SMALL[k] == 18) && WHOLE[i] > 0xFFFF) {
                continue;
            }
            whole(SMALL[k], WHOLE[i], 0);
        }
    }
    for (i = 0; i < sizeof LONG / sizeof LONG[0]; i++) {
        whole(20, LONG[i][1], LONG[i][0]);
        whole(21, LONG[i][1], LONG[i][0]);
    }
    for (i = 0; i < sizeof FLOATS / sizeof FLOATS[0]; i++) {
        real("float.", 4, 0, FLOATS[i]);
    }
    for (i = 0; i < sizeof DOUBLES / sizeof DOUBLES[0]; i++) {
        real("double.", 5, DOUBLES[i][0], DOUBLES[i][1]);
    }
    for (i = 0; i < sizeof MONEY / sizeof MONEY[0]; i++) {
        real("money.", 6, MONEY[i][0], MONEY[i][1]);
    }
    for (i = 0; i <= 0x48; i++) {
        if (i == 8 || i == 9 || i == 12 || i == 13 || i == VT_RECORD) {
            continue;
        }
        set_variant(&value, i, 7, 0);
        add_text("kinds.");
        add_number(i);
        changed(&value, 0, 3);
        changed(&value, 0, 8);
        changed(&value, 0, i);
        finish();
    }
    for (i = 0; i < sizeof FLAGS / sizeof FLAGS[0]; i++) {
        set_variant(&value, 3 | FLAGS[i], (FLAGS[i] & VT_BYREF) != 0 ? (DWORD)&number : 0, 0);
        add_text("kinds.");
        add_number(3 | FLAGS[i]);
        changed(&value, 0, 3);
        changed(&value, 0, 8);
        changed(&value, 0, 3 | FLAGS[i]);
        finish();
    }
    for (i = 0; i <= 0x48; i++) {
        set_variant(&value, 3, 7, 0);
        add_text("to.");
        add_number(i);
        changed(&value, 0, i);
        finish();
    }
    for (i = 0; i < sizeof FLAGS / sizeof FLAGS[0]; i++) {
        set_variant(&value, 3, 7, 0);
        add_text("to.");
        changed(&value, 0, 3 | FLAGS[i]);
        finish();
    }
    put("varnumber: end\r\n");
    ExitProcess(42);
}
