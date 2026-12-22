/*
 * XInput の、つないだコントローラが無いときの答え (xinput1_4・xinput9_1_0・xinput1_3)。
 *
 * 書くもの: どの DLL があるか、名前と序数の export、番号 0 から 4 と 0xFF・-1 の答え、出力の入れ物を書いたか、旗と種類の検査。
 * 各呼び出しの前に最後のエラーを 1234、入れ物を 0xEE で埋める。
 */
#include "out.h"

typedef unsigned char BYTE;
typedef DWORD(WINAPI *CALL1)(DWORD);
typedef DWORD(WINAPI *CALL2)(DWORD, void *);
typedef DWORD(WINAPI *CALL3)(DWORD, DWORD, void *);
typedef DWORD(WINAPI *CALL5)(DWORD, void *, void *, void *, void *);
typedef void(WINAPI *ENABLE)(BOOL);
IMPORT HANDLE WINAPI LoadLibraryA(LPCSTR name);
IMPORT void *WINAPI GetProcAddress(HANDLE module, LPCSTR name);

#define MARK 1234u

static BYTE room[64];

static void fill(void) {
    int i;
    for (i = 0; i < (int)sizeof room; i++) {
        room[i] = 0xEE;
    }
    SetLastError(MARK);
}

static void result(const char *name, DWORD user, DWORD got) {
    DWORD error = GetLastError();
    int i;
    int written = 0;
    DWORD sum = 0;
    for (i = 0; i < (int)sizeof room; i++) {
        if (room[i] != 0xEE) {
            written = i + 1;
        }
        sum = sum * 31 + room[i];
    }
    put("  ");
    put(name);
    put(" user=");
    put_hex(user);
    put(" got=");
    put_hex(got);
    put(" error=");
    put_hex(error);
    put(" written=");
    put_hex((DWORD)written);
    if (written > 0 && written <= 8) {
        put(" bytes=");
        put_hex((DWORD)room[0] | (DWORD)room[1] << 8 | (DWORD)room[2] << 16 | (DWORD)room[3] << 24);
        put(" ");
        put_hex((DWORD)room[4] | (DWORD)room[5] << 8 | (DWORD)room[6] << 16 | (DWORD)room[7] << 24);
    }
    put(" sum=");
    put_hex(sum);
    put("\r\n");
}

static void users(HANDLE module) {
    static const DWORD numbers[] = {0, 1, 2, 3, 4, 0xFF, 0xFFFFFFFF};
    CALL2 state = (CALL2)GetProcAddress(module, "XInputGetState");
    CALL2 set = (CALL2)GetProcAddress(module, "XInputSetState");
    CALL3 caps = (CALL3)GetProcAddress(module, "XInputGetCapabilities");
    CALL3 battery = (CALL3)GetProcAddress(module, "XInputGetBatteryInformation");
    CALL3 stroke = (CALL3)GetProcAddress(module, "XInputGetKeystroke");
    CALL3 sound = (CALL3)GetProcAddress(module, "XInputGetDSoundAudioDeviceGuids");
    CALL5 audio = (CALL5)GetProcAddress(module, "XInputGetAudioDeviceIds");
    CALL2 hidden = (CALL2)GetProcAddress(module, (LPCSTR)100);
    int i;
    for (i = 0; i < (int)(sizeof numbers / sizeof numbers[0]); i++) {
        DWORD user = numbers[i];
        fill();
        result("state", user, state(user, room));
        fill();
        result("caps", user, caps(user, 0, room));
        fill();
        result("caps.gamepad", user, caps(user, 1, room));
        fill();
        result("caps.flags", user, caps(user, 2, room));
        fill();
        room[0] = 0;
        room[1] = 0;
        room[2] = 0;
        room[3] = 0;
        result("set", user, set(user, room));
        if (battery != NULL) {
            fill();
            result("battery", user, battery(user, 0, room));
            fill();
            result("battery.headset", user, battery(user, 1, room));
            fill();
            result("battery.type", user, battery(user, 2, room));
        }
        if (stroke != NULL) {
            fill();
            result("stroke", user, stroke(user, 0, room));
            fill();
            result("stroke.again", user, stroke(user, 0, room));
            fill();
            result("stroke.reserved", user, stroke(user, 1, room));
        }
        if (sound != NULL) {
            fill();
            result("sound", user, ((CALL3)sound)(user, (DWORD)room, room + 16));
        }
        if (audio != NULL) {
            DWORD count1 = 8;
            DWORD count2 = 8;
            fill();
            result("audio", user, audio(user, room, &count1, room + 32, &count2));
            put("  audio.counts=");
            put_hex(count1);
            put(" ");
            put_hex(count2);
            put("\r\n");
        }
        if (hidden != NULL) {
            fill();
            result("hidden", user, hidden(user, room));
        }
    }
    fill();
    result("state.null", 0, state(0, NULL));
    fill();
    result("state.null", 4, state(4, NULL));
    fill();
    result("caps.null", 0, caps(0, 0, NULL));
    fill();
    result("set.null", 0, set(0, NULL));
    if (battery != NULL) {
        fill();
        result("battery.null", 0, battery(0, 0, NULL));
    }
    if (stroke != NULL) {
        fill();
        result("stroke.null", 0, stroke(0, 0, NULL));
    }
}

static void library(const char *name) {
    static const char *const names[] = {"DllMain", "XInputGetState", "XInputSetState", "XInputGetCapabilities", "XInputEnable", "XInputGetDSoundAudioDeviceGuids", "XInputGetBatteryInformation", "XInputGetKeystroke", "XInputGetAudioDeviceIds"};
    HANDLE module;
    ENABLE enable;
    DWORD i;
    DWORD n;
    SetLastError(MARK);
    module = LoadLibraryA(name);
    put(name);
    put(module == NULL ? " missing" : " loaded");
    line(" error", GetLastError());
    if (module == NULL) {
        return;
    }
    for (i = 0; i < sizeof names / sizeof names[0]; i++) {
        void *named = GetProcAddress(module, names[i]);
        put("  ");
        put(names[i]);
        put(named == NULL ? " none" : " ordinal=");
        for (n = 1; named != NULL && n < 120; n++) {
            if (GetProcAddress(module, (LPCSTR)n) == named) {
                put_hex(n);
                break;
            }
        }
        put("\r\n");
    }
    for (n = 100; n < 112; n++) {
        if (GetProcAddress(module, (LPCSTR)n) != NULL) {
            line("  ordinal", n);
        }
    }
    users(module);
    enable = (ENABLE)GetProcAddress(module, "XInputEnable");
    if (enable != NULL) {
        CALL2 state = (CALL2)GetProcAddress(module, "XInputGetState");
        fill();
        enable(FALSE);
        line("  disabled error", GetLastError());
        fill();
        result("state.disabled", 0, state(0, room));
        fill();
        enable(TRUE);
        line("  enabled error", GetLastError());
    }
}

void entry(void) {
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("xinput: start\r\n");
    library("xinput1_4.dll");
    library("xinput9_1_0.dll");
    library("xinput1_3.dll");
    library("xinput1_2.dll");
    library("xinput1_1.dll");
    put("xinput: end\r\n");
    ExitProcess(42);
}
