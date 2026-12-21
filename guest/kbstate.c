/*
 * キーの状態をまとめて書く縦断シナリオ (user32 の SetKeyboardState・GetKeyboardState・GetKeyState)。古い体験版 (113f) は、始めに 256 バイトの
 * 状態を SetKeyboardState で書く。
 *
 * 待ち行列の無いスレッドで全てのバイトを違う値にして書き、読み直した状態を全て書く (Windows は各キーに押下と切り替えの印だけを持つ)。
 * 次に全て 0 を書いて読み直し、別のスレッドの状態が変わらないこと、GetKeyState の答えも問う。
 */
#include "out.h"
#include "user.h"

typedef unsigned char BYTE;
IMPORT BOOL WINAPI SetKeyboardState(const BYTE *state);
IMPORT BOOL WINAPI GetKeyboardState(BYTE *state);
IMPORT short WINAPI GetKeyState(int key);
IMPORT HANDLE WINAPI CreateThread(LPVOID security, DWORD stack, DWORD(WINAPI *start)(LPVOID), LPVOID parameter, DWORD flags,
                                  DWORD *id);

#define MARK 1234u
#define INFINITE 0xFFFFFFFFu
#define VK_CAPITAL 0x14u
#define VK_NUMLOCK 0x90u
#define VK_SCROLL 0x91u

static void result(const char *name, DWORD value) {
    DWORD error = GetLastError();
    put(name);
    put("=");
    put_hex(value);
    put(" error=");
    put_hex(error);
    put("\r\n");
}

static void put_byte(DWORD value) {
    static const char digits[] = "0123456789abcdef";
    char pair[3];
    pair[0] = digits[(value >> 4) & 0xFu];
    pair[1] = digits[value & 0xFu];
    pair[2] = 0;
    put(pair);
}

/* 状態を読み直して 0 でないキーを書く。`locks` が偽なら機器で変わる切り替えのキーを除く。 */
static void show(const char *name, int locks) {
    BYTE keys[256];
    DWORD i;
    for (i = 0; i < 256; i++) {
        keys[i] = 0xCC;
    }
    SetLastError(MARK);
    result(name, (DWORD)GetKeyboardState(keys));
    put("  keys=");
    for (i = 0; i < 256; i++) {
        if (keys[i] != 0 && (locks || (i != VK_CAPITAL && i != VK_NUMLOCK && i != VK_SCROLL))) {
            put_byte(i);
            put(":");
            put_byte(keys[i]);
            put(" ");
        }
    }
    put("\r\n");
}

static void key(const char *name, int code) {
    SetLastError(MARK);
    result(name, (DWORD)GetKeyState(code));
}

static DWORD WINAPI worker(LPVOID parameter) {
    BYTE keys[256];
    DWORD i;
    (void)parameter;
    show("worker.state", 0);
    for (i = 0; i < 256; i++) {
        keys[i] = 0;
    }
    keys[0x41] = 0x80;
    SetLastError(MARK);
    result("worker.set", (DWORD)SetKeyboardState(keys));
    show("worker.after", 1);
    return 9;
}

void entry(void) {
    BYTE keys[256];
    HANDLE thread;
    DWORD i;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("kbstate: start\r\n");
    for (i = 0; i < 256; i++) {
        keys[i] = (BYTE)i;
    }
    SetLastError(MARK);
    result("set.ramp", (DWORD)SetKeyboardState(keys));
    show("ramp", 1);
    key("key.00", 0x00);
    key("key.01", 0x01);
    key("key.41", 0x41);
    key("key.80", 0x80);
    key("key.81", 0x81);
    key("key.fe", 0xFE);
    key("key.ff", 0xFF);
    thread = CreateThread(NULL, 0, worker, NULL, 0, NULL);
    line("worker.wait", WaitForSingleObject(thread, INFINITE));
    show("main.after_worker", 1);
    for (i = 0; i < 256; i++) {
        keys[i] = 0;
    }
    SetLastError(MARK);
    result("set.zero", (DWORD)SetKeyboardState(keys));
    show("zero", 1);
    key("key.zero.41", 0x41);
    key("key.zero.14", 0x14);
    put("kbstate: end\r\n");
    ExitProcess(42);
}
