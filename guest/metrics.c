/*
 * GetSystemMetrics の全ての番号の値の縦断シナリオ (user32):
 *
 * - 番号 0x00-0x5F、0x1000-0x1004、0x2000-0x2004 の値と最後のエラー。
 * - もう一度全ての番号を読み、一度目と違う値だけを書く (同じ実行の中で変わる番号を見つける)。
 *
 * 各行の前に最後のエラーを 1234 にする。CI の Windows (96 DPI、1024x768) の値が sake の表の元になる。
 */
#include "out.h"

IMPORT int WINAPI GetSystemMetrics(int index);

#define MARK 1234u
#define LOW 0x60
#define HIGH 5

static int first[LOW + 2 * HIGH];

static int index_at(int slot) {
    if (slot < LOW) {
        return slot;
    }
    if (slot < LOW + HIGH) {
        return 0x1000 + (slot - LOW);
    }
    return 0x2000 + (slot - LOW - HIGH);
}

void entry(void) {
    int slot;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    for (slot = 0; slot < LOW + 2 * HIGH; slot++) {
        int index = index_at(slot);
        SetLastError(MARK);
        first[slot] = GetSystemMetrics(index);
        put("metric.");
        put_hex((DWORD)index);
        put("=");
        put_hex((DWORD)first[slot]);
        put(" error=");
        put_hex(GetLastError());
        put("\r\n");
    }
    for (slot = 0; slot < LOW + 2 * HIGH; slot++) {
        int index = index_at(slot);
        int again = GetSystemMetrics(index);
        if (again != first[slot]) {
            put("changed.");
            put_hex((DWORD)index);
            put("=");
            put_hex((DWORD)again);
            put("\r\n");
        }
    }
    put("metrics: exit\r\n");
    ExitProcess(42);
}
