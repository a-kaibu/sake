/*
 * XInputEnable(FALSE) の後の、つないだコントローラが無いときの XInput の答え (xinput1_4・xinput1_3)。
 *
 * 止めている間の各関数を番号 0・4・0xFF と NULL の入れ物で呼び、止め直してから戻した後の答えも書く。書き方は guest/xinput.h。
 * DLL は guest/xinput.c と違う順に読み込み、読み込んだ直後の最後のエラーが順に依るかも確かめる。
 */
#include "xinput.h"

static void every(HANDLE module, DWORD user, void *into) {
    CALL2 state = (CALL2)GetProcAddress(module, "XInputGetState");
    CALL2 set = (CALL2)GetProcAddress(module, "XInputSetState");
    CALL3 caps = (CALL3)GetProcAddress(module, "XInputGetCapabilities");
    CALL3 battery = (CALL3)GetProcAddress(module, "XInputGetBatteryInformation");
    CALL3 stroke = (CALL3)GetProcAddress(module, "XInputGetKeystroke");
    CALL_SOUND sound = (CALL_SOUND)GetProcAddress(module, "XInputGetDSoundAudioDeviceGuids");
    CALL5 audio = (CALL5)GetProcAddress(module, "XInputGetAudioDeviceIds");
    CALL2 hidden = (CALL2)GetProcAddress(module, (LPCSTR)100);
    fill();
    result("state", user, state(user, into));
    fill();
    result("caps", user, caps(user, 0, into));
    fill();
    result("caps.flags", user, caps(user, 2, into));
    fill();
    room[0] = 0;
    room[1] = 0;
    room[2] = 0;
    room[3] = 0;
    result("set", user, set(user, into));
    fill();
    result("battery", user, battery(user, 0, into));
    fill();
    result("stroke", user, stroke(user, 0, into));
    fill();
    result("hidden", user, hidden(user, into));
    if (sound != NULL && into != NULL) {
        fill();
        result("sound", user, sound(user, into, room + 16));
    }
    if (audio != NULL && into != NULL) {
        DWORD count1 = 8;
        DWORD count2 = 8;
        fill();
        result("audio", user, audio(user, into, &count1, room + 32, &count2));
        line("  audio.count1", count1);
        line("  audio.count2", count2);
    }
}

/* 止めていない間の、無い番号と NULL の入れ物の組。 */
static void nulls(HANDLE module) {
    static const DWORD numbers[] = {0, 4, 0xFF};
    CALL3 stroke = (CALL3)GetProcAddress(module, "XInputGetKeystroke");
    CALL_SOUND sound = (CALL_SOUND)GetProcAddress(module, "XInputGetDSoundAudioDeviceGuids");
    CALL5 audio = (CALL5)GetProcAddress(module, "XInputGetAudioDeviceIds");
    int i;
    for (i = 0; i < 3; i++) {
        DWORD count = 8;
        if (stroke != NULL) {
            fill();
            result("null.stroke", numbers[i], stroke(numbers[i], 0, NULL));
        }
        if (sound != NULL) {
            fill();
            result("null.sound.first", numbers[i], sound(numbers[i], NULL, room + 16));
            fill();
            result("null.sound.second", numbers[i], sound(numbers[i], room, NULL));
            fill();
            result("null.sound.both", numbers[i], sound(numbers[i], NULL, NULL));
        }
        if (audio != NULL) {
            fill();
            result("null.audio.all", numbers[i], audio(numbers[i], NULL, NULL, NULL, NULL));
            fill();
            result("null.audio.count", numbers[i], audio(numbers[i], room, NULL, room + 32, &count));
            fill();
            result("null.audio.second", numbers[i], audio(numbers[i], room, &count, room + 32, NULL));
            fill();
            result("null.audio.render", numbers[i], audio(numbers[i], NULL, &count, room + 32, &count));
            fill();
            result("null.audio.capture", numbers[i], audio(numbers[i], room, &count, NULL, &count));
        }
    }
}

static void library(const char *name) {
    HANDLE module;
    ENABLE enable;
    CALL2 state;
    SetLastError(MARK);
    module = LoadLibraryA(name);
    put(name);
    put(module == NULL ? " missing" : " loaded");
    line(" error", GetLastError());
    if (module == NULL) {
        return;
    }
    nulls(module);
    enable = (ENABLE)GetProcAddress(module, "XInputEnable");
    if (enable == NULL) {
        return;
    }
    state = (CALL2)GetProcAddress(module, "XInputGetState");
    fill();
    enable(FALSE);
    line("  off error", GetLastError());
    every(module, 0, room);
    every(module, 3, room);
    every(module, 4, room);
    every(module, 0xFF, room);
    every(module, 0, NULL);
    fill();
    enable(FALSE);
    line("  off.again error", GetLastError());
    fill();
    result("off.again", 0, state(0, room));
    fill();
    enable(2);
    line("  on.two error", GetLastError());
    fill();
    result("on.two", 0, state(0, room));
    fill();
    enable(FALSE);
    enable(TRUE);
    line("  on error", GetLastError());
    fill();
    result("on", 0, state(0, room));
}

void entry(void) {
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("xinputoff: start\r\n");
    library("xinput9_1_0.dll");
    library("xinput1_3.dll");
    library("xinput1_4.dll");
    put("xinputoff: end\r\n");
    ExitProcess(42);
}
