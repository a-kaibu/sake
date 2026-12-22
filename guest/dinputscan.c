/*
 * DirectInput 8 のキーボードの、走査コードから番号 (DIK_*) への対応: どのキーにも割り当ての無い仮想キー (0xE8) に、拡張キーの印の
 * 無い 0x00 から 0xFF と、印のある 0x00 から 0xFF の走査コードを一つずつ付けて SendInput で押し、GetDeviceState の変わった番号を
 * 書く。走査コードと同じ (印があれば 0x80 を足した) 番号だけが変わったなら書かず、違うものだけを書く。
 *
 * キーを送る前に、前面がこのプロセスのウィンドウであることを毎回確かめ、違えば送らずに終える。
 */
#include "out.h"
#include "input.h"
#include "dinput.h"

#define UNASSIGNED 0xE8u

static OBJECTFORMAT objects[256];
static DATAFORMAT keyboard_format;
static BYTE state[256];
static HWND window;
static HANDLE idle;

static LRESULT CALLBACK proc(HWND hwnd, UINT msg, WPARAM wparam, LPARAM lparam) {
    return DefWindowProcA(hwnd, msg, wparam, lparam);
}

static void settle(DWORD wait) {
    MSG msg;
    while (PeekMessageA(&msg, NULL, 0, 0, PM_REMOVE)) {
        DispatchMessageA(&msg);
    }
    WaitForSingleObject(idle, wait);
    while (PeekMessageA(&msg, NULL, 0, 0, PM_REMOVE)) {
        DispatchMessageA(&msg);
    }
}

static void press(WORD scan, DWORD flags) {
    INPUT input;
    if (GetForegroundWindow() != window) {
        put("guard: not foreground, no key sent\r\n");
        ExitProcess(3);
    }
    input.type = INPUT_KEYBOARD;
    input.u.ki.vk = UNASSIGNED;
    input.u.ki.scan = scan;
    input.u.ki.flags = flags;
    input.u.ki.time = 0;
    input.u.ki.extra = 0;
    if (SendInput(1, &input, sizeof input) != 1) {
        put("send failed\r\n");
    }
    settle((flags & KEYEVENTF_KEYUP) != 0 ? 0u : 5u);
}

/* 押した走査コードの行を、番号が走査コードと同じ一つでなければ書く。同じなら 1。 */
static DWORD check(void *device, DWORD code, DWORD expected) {
    DWORD count = 0;
    DWORD i;
    for (i = 0; i < sizeof state; i++) {
        state[i] = 0;
    }
    if (SLOT(device, 9, GETSTATE)(device, sizeof state, state) != 0) {
        put("state failed\r\n");
        ExitProcess(4);
    }
    for (i = 0; i < sizeof state; i++) {
        count += state[i] != 0;
    }
    if (count == 1 && state[expected & 0xFFu] == 0x80) {
        return 1;
    }
    put("scan ");
    put_hex(code);
    put(" keys=");
    put_hex(count);
    for (i = 0; i < sizeof state; i++) {
        if (state[i] != 0) {
            put(" ");
            put_hex(i);
            put(":");
            put_hex(state[i]);
        }
    }
    put("\r\n");
    return 0;
}

void entry(void) {
    WNDCLASSA wc = {0};
    void *input = NULL;
    void *device = NULL;
    DWORD i;
    DWORD extended;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("dinputscan: start\r\n");
    idle = CreateEventA(NULL, TRUE, FALSE, NULL);
    wc.proc = proc;
    wc.instance = GetModuleHandleA(NULL);
    wc.class_name = "SakeDinputScan";
    line("class", RegisterClassA(&wc) != 0);
    window = CreateWindowExA(0, "SakeDinputScan", "scan", WS_POPUP, 100, 100, 200, 150, NULL, NULL, wc.instance, NULL);
    line("window", window != NULL);
    if (DirectInput8Create(wc.instance, DIRECTINPUT_VERSION, &IID_DI8A, &input, NULL) != 0 || SLOT(input, 3, CREATEDEVICE)(input, &KEYBOARD, &device, NULL) != 0) {
        ExitProcess(1);
    }
    for (i = 0; i < 256; i++) {
        objects[i].guid = &KEY;
        objects[i].offset = i;
        objects[i].type = 0x8000000Cu | (i << 8);
        objects[i].flags = 0;
    }
    keyboard_format.size = sizeof keyboard_format;
    keyboard_format.object_size = sizeof objects[0];
    keyboard_format.flags = 2u;
    keyboard_format.data_size = 256u;
    keyboard_format.count = 256u;
    keyboard_format.objects = objects;
    line("format", (DWORD)SLOT(device, 11, SETFORMAT)(device, &keyboard_format));
    line("coop", (DWORD)SLOT(device, 13, SETCOOP)(device, window, 6u));
    ShowWindow(window, SW_SHOWNORMAL);
    settle(50);
    line("last_input", take_last_input());
    line("foreground", (DWORD)SetForegroundWindow(window));
    settle(50);
    line("acquire", (DWORD)SLOT(device, 7, PLAIN)(device));
    for (extended = 0; extended < 2; extended++) {
        DWORD same = 0;
        for (i = 0; i < 0x100; i++) {
            DWORD flags = extended ? KEYEVENTF_EXTENDEDKEY : 0u;
            press((WORD)i, flags);
            same += check(device, (extended << 8) | i, (extended << 7) | i);
            press((WORD)i, flags | KEYEVENTF_KEYUP);
        }
        line(extended ? "same.extended" : "same.plain", same);
    }
    line("device.release", SLOT(device, 2, REFFN)(device));
    line("input.release", SLOT(input, 2, REFFN)(input));
    line("destroy", (DWORD)DestroyWindow(window));
    put("dinputscan: end\r\n");
    ExitProcess(42);
}
