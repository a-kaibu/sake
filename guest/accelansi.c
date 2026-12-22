/*
 * TranslateAcceleratorA・TranslateAcceleratorW が WM_CHAR と WM_SYSCHAR の wParam をどの文字として表に合わせるか。
 *
 * 0 から 0xFFFF の全ての文字の行を、番号を文字と同じ値にして三つの表に分けて作り、wParam を一つずつ渡して、受けた WM_COMMAND の
 * 番号 (合った文字) を書く。どの行にも合わなければ none。システムメニューの番号と重ならないように、システムメニューの無い隠れた
 * ウィンドウへ送る。
 */
#include "out.h"
#include "user.h"

typedef struct {
    unsigned char flags;
    unsigned short key;
    unsigned short command;
} ACCEL;

typedef int(WINAPI *TRANSLATE)(HWND, HANDLE, MSG *);

IMPORT HANDLE WINAPI CreateAcceleratorTableW(const ACCEL *rows, int count);
IMPORT int WINAPI TranslateAcceleratorA(HWND hwnd, HANDLE table, MSG *msg);
IMPORT int WINAPI TranslateAcceleratorW(HWND hwnd, HANDLE table, MSG *msg);

#define CHARACTER 0x0102u
#define SYSCHAR 0x0106u
#define PART 0x6000u

static ACCEL rows[PART];
static HANDLE tables[3];
static DWORD command;

static LRESULT CALLBACK proc(HWND hwnd, UINT msg, WPARAM wparam, LPARAM lparam) {
    if (msg == 0x0111u) {
        command = wparam & 0xFFFFu;
        return 0;
    }
    return DefWindowProcA(hwnd, msg, wparam, lparam);
}

static void one(const char *name, TRANSLATE call, HWND hwnd, UINT message, WPARAM wparam) {
    MSG msg;
    int i;
    int found = 0;
    msg.hwnd = hwnd;
    msg.message = message;
    msg.wparam = wparam;
    msg.lparam = 1;
    msg.time = 0;
    msg.pt.x = 0;
    msg.pt.y = 0;
    put(name);
    for (i = 0; i < 3; i++) {
        if (call(hwnd, tables[i], &msg)) {
            put(" ");
            put_hex(command);
            found++;
        }
    }
    if (found == 0) {
        put(" none");
    }
}

void entry(void) {
    static WNDCLASSA wc;
    static const DWORD values[] = {
        0x00, 0x41, 0x7F, 0x80, 0x81, 0x82, 0x92, 0xA0, 0xA1, 0xB1, 0xDF, 0xE0, 0xE9, 0xFC, 0xFD, 0xFF,
        0x0141, 0x4100, 0x4142, 0x8200, 0x0082, 0xA082, 0x82A0, 0x4082, 0x8240, 0xB141, 0x41B1, 0xB1B2, 0xFF82, 0x82FF, 0x2082, 0x8220,
        0x8081, 0x8180, 0x4F89, 0x894F, 0xFCFC, 0xFDFD, 0x80A0, 0xA080,
        0x10041, 0x10082, 0x100B1, 0x1A082, 0x182A0, 0x1B141, 0x1234A082, 0x123482A0, 0x12340041, 0xFFFF0041, 0x80000082, 0x00820000, 0x82A00000,
        0x3042, 0x20AC, 0xFFFF, 0x1FFFF, 0xFFFFFFFF
    };
    HINSTANCE instance;
    HWND hwnd;
    DWORD part;
    DWORD i;
    DWORD count;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    instance = GetModuleHandleA(NULL);
    wc.proc = proc;
    wc.instance = instance;
    wc.class_name = "SakeAccelAnsi";
    line("class", RegisterClassA(&wc) != 0);
    hwnd = CreateWindowExA(0, "SakeAccelAnsi", "ansi", WS_POPUP, 0, 0, 320, 240, NULL, NULL, instance, NULL);
    line("window", hwnd != NULL);
    for (part = 0; part < 3; part++) {
        count = part < 2 ? PART : 0x10000u - 2 * PART;
        for (i = 0; i < count; i++) {
            rows[i].flags = 0;
            rows[i].key = (unsigned short)(part * PART + i);
            rows[i].command = rows[i].key;
        }
        tables[part] = CreateAcceleratorTableW(rows, (int)count);
        line("table", tables[part] != NULL);
    }
    for (i = 0; i < sizeof(values) / sizeof(values[0]); i++) {
        put_hex(values[i]);
        one(": a.char", TranslateAcceleratorA, hwnd, CHARACTER, values[i]);
        one(" a.syschar", TranslateAcceleratorA, hwnd, SYSCHAR, values[i]);
        one(" w.char", TranslateAcceleratorW, hwnd, CHARACTER, values[i]);
        one(" w.syschar", TranslateAcceleratorW, hwnd, SYSCHAR, values[i]);
        put("\r\n");
    }
    put("accelansi: exit\r\n");
    ExitProcess(42);
}
