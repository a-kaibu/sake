/*
 * DirectInput 8 の、プロセスで初めての Acquire が DISCL_BACKGROUND の装置のときの最後のエラー (体験版 e155)。guest/dinput8.c は
 * 協調レベルを据えていない装置を初めに取得する。取得した装置の種類で決まるのか、初めての取得かで決まるのかを分ける。
 * ウィンドウは見せず、キーも送らない。
 */
#include "out.h"
#include "input.h"
#include "dinput.h"

static OBJECTFORMAT objects[256];
static DATAFORMAT keyboard_format;

static void acquire(const char *name, void *device) {
    HRESULT hr;
    SetLastError(MARK);
    hr = SLOT(device, 7, PLAIN)(device);
    line(name, (DWORD)hr);
    line("  error", GetLastError());
}

static void *keyboard(void *input) {
    void *device = NULL;
    if (SLOT(input, 3, CREATEDEVICE)(input, &KEYBOARD, &device, NULL) != 0 || SLOT(device, 11, SETFORMAT)(device, &keyboard_format) != 0) {
        ExitProcess(2);
    }
    return device;
}

void entry(void) {
    void *input = NULL;
    void *back;
    void *plain;
    DWORD i;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("dinputfirst: start\r\n");
    if (DirectInput8Create(GetModuleHandleA(NULL), 0x0800u, &IID_DI8A, &input, NULL) != 0) {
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
    back = keyboard(input);
    plain = keyboard(input);
    line("back.coop", (DWORD)SLOT(back, 13, SETCOOP)(back, NULL, 10u));
    acquire("back.first", back);
    acquire("plain.second", plain);
    line("back.unacquire", (DWORD)SLOT(back, 8, PLAIN)(back));
    acquire("back.again", back);
    line("plain.unacquire", (DWORD)SLOT(plain, 8, PLAIN)(plain));
    line("back.unacquire.last", (DWORD)SLOT(back, 8, PLAIN)(back));
    acquire("plain.alone", plain);
    line("plain.release", SLOT(plain, 2, REFFN)(plain));
    line("back.release", SLOT(back, 2, REFFN)(back));
    line("input.release", SLOT(input, 2, REFFN)(input));
    put("dinputfirst: end\r\n");
    ExitProcess(42);
}
