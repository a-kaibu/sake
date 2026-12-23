/*
 * oleaut32 の VARIANT の二項の計算を、下の値の全ての組で測るゲストの本体 (guest/varadd.c など)。
 *
 * 行は 計算.左の番号 (右の番号の前半と後半で二行)、列は右の値。答えは 種類:値、失敗は #番号。
 */
#ifndef SAKE_GUEST_VARPAIR_H
#define SAKE_GUEST_VARPAIR_H

#include "varvalue.h"

static const WCHAR HALF[] = {'2', '.', '5', 0}, MINUS[] = {'-', '3', 0}, WORD[] = {'a', 'b', 'c', 0}, BLANK[] = {0}, HUGE[] = {'1', 'e', '4', '0', '0', 0}, HEX[] = {'&', 'H', '1', '0', 0};

static const Sample SAMPLES[] = {
    {0, 0, 0, 0, 0, 0, NULL}, {1, 0, 0, 0, 0, 0, NULL},
    /* I2 */
    {2, 0, 0, 0, 0, 0, NULL}, {2, 0, 0, 0, 0, 1, NULL}, {2, 0, 0, 0, 0, 0xFFFF, NULL}, {2, 0, 0, 0, 0, 181, NULL}, {2, 0, 0, 0, 0, 0xFF4A, NULL}, {2, 0, 0, 0, 0, 0x7FFF, NULL}, {2, 0, 0, 0, 0, 0x8000, NULL},
    /* I4 */
    {3, 0, 0, 0, 0, 3, NULL}, {3, 0, 0, 0, 0, 0xFFFFFFFE, NULL}, {3, 0, 0, 0, 0, 46341, NULL}, {3, 0, 0, 0, 0, 0x10000, NULL}, {3, 0, 0, 0, 0, 0x7FFFFFFF, NULL}, {3, 0, 0, 0, 0, 0x80000000, NULL},
    /* UI1 */
    {17, 0, 0, 0, 0, 0, NULL}, {17, 0, 0, 0, 0, 1, NULL}, {17, 0, 0, 0, 0, 16, NULL}, {17, 0, 0, 0, 0, 255, NULL},
    /* BOOL */
    {11, 0, 0, 0, 0, 0xFFFF, NULL}, {11, 0, 0, 0, 0, 0, NULL},
    /* I8: 2, -1, 3037000500, 2^53+1, 最大, 最小 */
    {20, 0, 0, 0, 0, 2, NULL}, {20, 0, 0, 0, 0xFFFFFFFF, 0xFFFFFFFF, NULL}, {20, 0, 0, 0, 0, 3037000500u, NULL}, {20, 0, 0, 0, 0x200000, 1, NULL}, {20, 0, 0, 0, 0x7FFFFFFF, 0xFFFFFFFF, NULL}, {20, 0, 0, 0, 0x80000000, 0, NULL},
    /* R4: 0.1, 2.5, -1.5, 2^24+2, 最大, 最小の非正規化数 */
    {4, 0, 0, 0, 0, 0x3DCCCCCD, NULL}, {4, 0, 0, 0, 0, 0x40200000, NULL}, {4, 0, 0, 0, 0, 0xBFC00000, NULL}, {4, 0, 0, 0, 0, 0x4B800001, NULL}, {4, 0, 0, 0, 0, 0x7F7FFFFF, NULL}, {4, 0, 0, 0, 0, 1, NULL},
    /* R8: 0.1, 2.5, -0.5, 1e300, 最小の非正規化数, 2147483647.5, 2^63 */
    {5, 0, 0, 0, 0x3FB99999, 0x9999999A, NULL}, {5, 0, 0, 0, 0x40040000, 0, NULL}, {5, 0, 0, 0, 0xBFE00000, 0, NULL}, {5, 0, 0, 0, 0x7E37E43C, 0x8800759C, NULL}, {5, 0, 0, 0, 0, 1, NULL}, {5, 0, 0, 0, 0x41DFFFFF, 0xFFE00000, NULL}, {5, 0, 0, 0, 0x43E00000, 0, NULL},
    /* CY: 0.0001, 1.5, -2.25, 1234.5678, 最大, 最小 */
    {6, 0, 0, 0, 0, 1, NULL}, {6, 0, 0, 0, 0, 15000, NULL}, {6, 0, 0, 0, 0xFFFFFFFF, 0xFFFFA81C, NULL}, {6, 0, 0, 0, 0, 12345678, NULL}, {6, 0, 0, 0, 0x7FFFFFFF, 0xFFFFFFFF, NULL}, {6, 0, 0, 0, 0x80000000, 0, NULL},
    /* DATE: 0.5, -1.25, 44000, 2958465.75, -657434 */
    {7, 0, 0, 0, 0x3FE00000, 0, NULL}, {7, 0, 0, 0, 0xBFF40000, 0, NULL}, {7, 0, 0, 0, 0x40E57C00, 0, NULL}, {7, 0, 0, 0, 0x41469240, 0xE0000000, NULL}, {7, 0, 0, 0, 0xC1241034, 0, NULL},
    /* DECIMAL: 0.1, 最大, 1e-28, -2.5, 3, -0 */
    {14, 1, 0, 0, 0, 1, NULL}, {14, 0, 0, 0xFFFFFFFF, 0xFFFFFFFF, 0xFFFFFFFF, NULL}, {14, 28, 0, 0, 0, 1, NULL}, {14, 1, 0x80, 0, 0, 25, NULL}, {14, 0, 0, 0, 0, 3, NULL}, {14, 0, 0x80, 0, 0, 0, NULL},
    /* BSTR */
    {8, 0, 0, 0, 0, 0, HALF}, {8, 0, 0, 0, 0, 0, MINUS}, {8, 0, 0, 0, 0, 0, WORD}, {8, 0, 0, 0, 0, 0, BLANK}, {8, 0, 0, 0, 0, 0, HUGE}, {8, 0, 0, 0, 0, 0, HEX},
};
#define SAMPLE_COUNT (sizeof SAMPLES / sizeof SAMPLES[0])


void entry(void) {
    DWORD left, right;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put(NAME ": start\r\n");
    for (left = 0; left < SAMPLE_COUNT; left++) {
        for (right = 0; right < SAMPLE_COUNT; right++) {
            VARIANT first, second, result;
            HRESULT got;
            if (right % 16 == 0) {
                if (right != 0) {
                    finish();
                }
                add_text(NAME ".");
                add_number(left);
                add('.');
                add_number(right);
            }
            sample(&first, &SAMPLES[left]);
            sample(&second, &SAMPLES[right]);
            VariantInit(&result);
            SetLastError(MARK);
            got = COMPUTE(&first, &second, &result);
            answered(got, &result);
            VariantClear(&first);
            VariantClear(&second);
        }
        finish();
    }
    put(NAME ": end\r\n");
    ExitProcess(42);
}
#endif
