/*
 * テクスチャを作る呼び出しが、どの形式・使い道・置き場所を通すかを測る Direct3D 8 のゲスト。1 行は置き場所 0 から 3 の順の、平ら・立方体・立体の答え。
 */
#include "d3d8dev.h"

static char made_digit(DWORD hr, void *made) {
    if (hr == 0) {
        SLOT(CALL0, made, 2)(made);
        return '0';
    }
    return hr == 0x8876086Cu ? '4' : hr == 0x8007000Eu ? 'e' : hr == 0x8876086Au ? '1' : '2';
}

/* 広い形式の深度の使い道は実機が作る。その深度の面は測っていないので、ここでは作らない。 */
static int deep_of_wide(DWORD format, DWORD usage) {
    int wide = format == 35 || format == 36 || format == 81 || format == 91 || format == 92 || (format >= 110 && format <= 116);
    return wide && (usage == 2 || usage == 3);
}

static void row(DWORD format, DWORD usage) {
    char digits[16];
    DWORD pool, at = 0;
    for (pool = 0; pool <= 3; pool++) {
        void *made = 0;
        DWORD hr = SLOT(CALL7, dev, DEVICE8_CREATE_TEXTURE)(dev, 8, 8, 1, usage, format, pool, (DWORD)&made);
        digits[at++] = made_digit(hr, made);
        made = 0;
        hr = SLOT(CALL6, dev, DEVICE8_CREATE_CUBE_TEXTURE)(dev, 8, 1, usage, format, pool, (DWORD)&made);
        digits[at++] = made_digit(hr, made);
        made = 0;
        hr = SLOT(CALL8, dev, DEVICE8_CREATE_VOLUME_TEXTURE)(dev, 8, 8, 4, 1, usage, format, pool, (DWORD)&made);
        digits[at++] = made_digit(hr, made);
    }
    digits[at] = 0;
    put("row.");
    put_hex(format);
    put(" ");
    put_hex(usage);
    put(" ");
    put(digits);
    put("\r\n");
}

void entry(void) {
    static const DWORD formats[] = {0, 20, 21, 22, 23, 24, 25, 26, 27, 28, 29, 30, 32, 34, 35, 36, 40, 41, 50, 51, 52, 60, 61, 62, 63, 64, 67,
        70, 71, 73, 75, 77, 79, 80, 81, 82, 91, 92, 100, 101, 102, 110, 111, 112, 113, 114, 115, 116,
        0x31545844, 0x33545844, 0x35545844, 0x32595559, 0x59565955, 0x56555941};
    static const DWORD usages[] = {0, 1, 2, 3, 8, 0x10, 0x100, 0x200, 0x201, 0x202, 0x400, 0x4000};
    DWORD i, k;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    start("d3d8formless");
    for (i = 0; i < sizeof formats / sizeof formats[0]; i++) {
        for (k = 0; k < sizeof usages / sizeof usages[0]; k++) {
            if (!deep_of_wide(formats[i], usages[k])) {
                row(formats[i], usages[k]);
            }
        }
    }
    put("d3d8formless: end\r\n");
    ExitProcess(42);
}
