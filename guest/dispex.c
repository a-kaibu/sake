/*
 * 画面の設定の列挙の W 版と Ex 版: EnumDisplaySettingsW・EnumDisplaySettingsExA・W (user32)。
 *
 * DEVMODE は 0xCC で埋めてから渡し、書かれた形を 32 ビットの語で書く。
 */
#include "out.h"

typedef unsigned short WCHAR16;

IMPORT BOOL WINAPI EnumDisplaySettingsW(const WCHAR16 *device, DWORD mode, void *devmode);
IMPORT BOOL WINAPI EnumDisplaySettingsExA(const char *device, DWORD mode, void *devmode, DWORD flags);
IMPORT BOOL WINAPI EnumDisplaySettingsExW(const WCHAR16 *device, DWORD mode, void *devmode, DWORD flags);
IMPORT BOOL WINAPI EnumDisplaySettingsA(const char *device, DWORD mode, void *devmode);

#define MARK 1234u
#define CURRENT 0xFFFFFFFFu
#define REGISTRY 0xFFFFFFFEu
#define BARE 0xFFFFFFFDu
#define NARROW 156u
#define WIDE 220u

static const WCHAR16 DISPLAY1[] = {'\\', '\\', '.', '\\', 'd', 'i', 's', 'p', 'l', 'a', 'y', '1', 0};
static const WCHAR16 MISSING[] = {'\\', '\\', '.', '\\', 'D', 'I', 'S', 'P', 'L', 'A', 'Y', '9', 0};
static DWORD mode_buffer[WIDE / 4];

static void fill(DWORD size_at) {
    DWORD i;
    for (i = 0; i < WIDE / 4; i++) {
        mode_buffer[i] = 0xCCCCCCCCu;
    }
    ((unsigned char *)mode_buffer)[size_at] = (unsigned char)(size_at == 36 ? NARROW : WIDE);
    ((unsigned char *)mode_buffer)[size_at + 1] = 0;
    ((unsigned char *)mode_buffer)[size_at + 2] = 0;
    ((unsigned char *)mode_buffer)[size_at + 3] = 0;
}

static void dump(DWORD len) {
    DWORD i;
    for (i = 0; i < len / 4; i++) {
        if (mode_buffer[i] != 0xCCCCCCCCu) {
            line(" at", i * 4);
            line(" word", mode_buffer[i]);
        }
    }
}

static void answered(const char *name, DWORD result) {
    DWORD error = GetLastError();
    line(name, result);
    line(" error", error);
}

static void shown(const char *name, DWORD result, DWORD len) {
    answered(name, result);
    dump(len);
}

/* dmSize を変えた Ex の呼び出し。 */
static void sized(DWORD size) {
    /* DEVMODEA より大きい dmSize の A は決まらない中身を写すので呼ばない。 */
    if (size <= NARROW) {
        fill(36);
        *(DWORD *)((unsigned char *)mode_buffer + 36) = size;
        SetLastError(MARK);
        line("exa.size", size);
        shown(" result", (DWORD)EnumDisplaySettingsExA(NULL, CURRENT, mode_buffer, 0), WIDE);
    }
    fill(68);
    *(DWORD *)((unsigned char *)mode_buffer + 68) = size;
    SetLastError(MARK);
    line("exw.size", size);
    shown(" result", (DWORD)EnumDisplaySettingsExW(NULL, CURRENT, mode_buffer, 0), WIDE);
}

/* 番号の順の設定の数 (flags を変えて数える)。 */
static DWORD count(DWORD flags) {
    DWORD i = 0;
    for (;;) {
        fill(68);
        if (!EnumDisplaySettingsExW(NULL, i, mode_buffer, flags) || i > 2000) {
            return i;
        }
        i++;
    }
}

void entry(void) {
    static const DWORD MODES[6] = {CURRENT, REGISTRY, BARE, 0, 38, 1000};
    static const DWORD FLAGS[3] = {0, 2, 4};
    DWORD i;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("dispex: start\r\n");
    for (i = 0; i < 6; i++) {
        fill(68);
        SetLastError(MARK);
        line("w", MODES[i]);
        shown(" result", (DWORD)EnumDisplaySettingsW(NULL, MODES[i], mode_buffer), WIDE);
    }
    fill(68);
    SetLastError(MARK);
    shown("w.named", (DWORD)EnumDisplaySettingsW(DISPLAY1, CURRENT, mode_buffer), WIDE);
    fill(68);
    SetLastError(MARK);
    shown("w.missing", (DWORD)EnumDisplaySettingsW(MISSING, CURRENT, mode_buffer), WIDE);
    for (i = 0; i < 3; i++) {
        fill(36);
        SetLastError(MARK);
        line("exa", FLAGS[i]);
        shown(" result", (DWORD)EnumDisplaySettingsExA(NULL, CURRENT, mode_buffer, FLAGS[i]), NARROW);
        fill(68);
        SetLastError(MARK);
        line("exw", FLAGS[i]);
        shown(" result", (DWORD)EnumDisplaySettingsExW(NULL, 0, mode_buffer, FLAGS[i]), WIDE);
        line(" count", count(FLAGS[i]));
    }

    /* 無い番号と無い装置名で Ex と x64 の A が何を書くか。 */
    fill(36);
    SetLastError(MARK);
    shown("exa.none", (DWORD)EnumDisplaySettingsExA(NULL, 1000, mode_buffer, 0), NARROW);
    fill(68);
    SetLastError(MARK);
    shown("exw.none", (DWORD)EnumDisplaySettingsExW(NULL, 1000, mode_buffer, 0), WIDE);
    fill(36);
    SetLastError(MARK);
    shown("exa.no.device", (DWORD)EnumDisplaySettingsExA("\\\\.\\DISPLAY9", CURRENT, mode_buffer, 0), NARROW);
    fill(68);
    SetLastError(MARK);
    shown("exw.no.device", (DWORD)EnumDisplaySettingsExW(MISSING, CURRENT, mode_buffer, 0), WIDE);
    for (i = 12; i < 15; i++) {
        fill(36);
        line("a", i);
        line(" result", (DWORD)EnumDisplaySettingsA(NULL, i, mode_buffer));
    }
    sized(124);
    sized(188);
    sized(200);

    put("dispex: end\r\n");
    ExitProcess(42);
}
