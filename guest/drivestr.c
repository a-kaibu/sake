/*
 * ドライブの根の並び (kernel32 の GetLogicalDriveStringsA)。古い体験版 (e155、NeXAS) は無い書庫を CD-ROM から探すために、
 * 0x104 バイトのバッファへドライブの根を並べて GetDriveTypeA で CD-ROM を選ぶ。
 *
 * ドライブの数と文字は機械で変わるので、書いた並びの形 (4 バイトずつの "X:\" が文字の順に並び、空の文字列で終わるか) と、
 * 数から決まる値との差だけを書く。
 */
#include "out.h"

IMPORT DWORD WINAPI GetLogicalDriveStringsA(DWORD length, char *buffer);

#define MARK 1234u

static char buffer[0x120];

static void fill(void) {
    DWORD i;
    for (i = 0; i < sizeof buffer; i++) {
        buffer[i] = 0x55;
    }
}

/* 先頭から変わったバイトの数 (最後に変わった場所の次)。 */
static DWORD touched(void) {
    DWORD i = sizeof buffer;
    while (i > 0 && buffer[i - 1] == 0x55) {
        i--;
    }
    return i;
}

static void show(const char *name, DWORD got, DWORD expected) {
    DWORD error = GetLastError();
    put(name);
    put(" result_minus_expected=");
    put_hex(got - expected);
    put(" error=");
    put_hex(error);
    put(" first=");
    put_hex((DWORD)buffer[0] & 0xFFu);
    put("\r\n");
}

void entry(void) {
    DWORD count = 0;
    DWORD ordered = 1;
    DWORD has_c = 0;
    DWORD chars;
    DWORD got;
    DWORD i;
    DWORD size;
    DWORD other_error = 0;
    DWORD other_result = 0;
    DWORD other_length = 0;
    DWORD other_root = 0;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("drivestr: start\r\n");
    fill();
    SetLastError(MARK);
    chars = GetLogicalDriveStringsA(0x104u, buffer);
    line("error", GetLastError());
    for (i = 0; i + 3 < sizeof buffer && buffer[i] != 0; i += 4) {
        if (buffer[i] < 'A' || buffer[i] > 'Z' || buffer[i + 1] != ':' || buffer[i + 2] != '\\' || buffer[i + 3] != 0 || (i > 0 && buffer[i] <= buffer[i - 4])) {
            ordered = 0;
        }
        if (buffer[i] == 'C') {
            has_c = 1;
        }
        count++;
    }
    line("ordered", ordered);
    line("has_c", has_c);
    line("some", count != 0);
    line("length_is_four_each", chars == count * 4);
    line("ends_after_one_nul", touched() == chars + 1);

    fill();
    SetLastError(MARK);
    got = GetLogicalDriveStringsA(chars + 1, buffer);
    line("exact.result", got == chars);
    line("exact.error", GetLastError());
    line("exact.touched", touched() == chars + 1);
    /* どの大きさでも: 収まる根 (後ろの 0 まで入るもの) だけが書かれ、返す値は全て収まるときだけ並びの長さ。 */
    for (size = 0; size <= chars + 1; size++) {
        DWORD fit = size == 0 ? 0 : (size - 1) / 4;
        DWORD written = fit == 0 ? 0 : fit * 4 + 1;
        fill();
        SetLastError(MARK);
        got = GetLogicalDriveStringsA(size, buffer);
        other_error += GetLastError() != MARK;
        other_result += got != (size > chars ? chars : chars + 1);
        other_length += touched() != written;
        other_root += fit != 0 && (buffer[fit * 4 - 4] < 'A' || buffer[fit * 4 - 3] != ':' || buffer[fit * 4 - 2] != '\\' || buffer[fit * 4 - 1] != 0 || buffer[fit * 4] != 0);
    }
    line("sizes.other_error", other_error);
    line("sizes.other_result", other_result);
    line("sizes.other_length", other_length);
    line("sizes.other_root", other_root);
    fill();
    SetLastError(MARK);
    got = GetLogicalDriveStringsA(0u, NULL);
    show("zero.null", got, chars + 1);
    put("drivestr: end\r\n");
    ExitProcess(42);
}
