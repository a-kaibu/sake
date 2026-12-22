/* 仮想のコントローラをつないだときの XInput の答え (1.4・9.1.0・1.3)。 */
#include "xinput.h"
IMPORT void WINAPI Sleep(DWORD ms);
#include "pad.h"

static HANDLE module;

static void call(const char *name, DWORD got, DWORD count) {
    DWORD error = GetLastError();
    put(name);
    put(" got=");
    put_hex(got);
    put(" error=");
    put_hex(error);
    hex_bytes(" room", room, count);
}

static DWORD base;

static void state(const char *name, DWORD user) {
    DWORD got;
    DWORD packet;
    fill();
    got = ((CALL2)GetProcAddress(module, "XInputGetState"))(user, room);
    if (got == 0) {
        packet = *(DWORD *)room;
        if (base == 0xFFFFFFFF) {
            base = packet;
        }
        *(DWORD *)room = packet - base;
    }
    call(name, got, 20);
}

static void stroke(const char *name, DWORD user) {
    DWORD i;
    for (i = 0; i < 12; i++) {
        DWORD got;
        fill();
        got = ((CALL3)GetProcAddress(module, "XInputGetKeystroke"))(user, 0, room);
        call(name, got, 8);
        if (got != 0) {
            break;
        }
    }
}

static void rest(const char *name, DWORD user) {
    CALL3 caps = (CALL3)GetProcAddress(module, "XInputGetCapabilities");
    CALL3 battery = (CALL3)GetProcAddress(module, "XInputGetBatteryInformation");
    CALL2 hidden = (CALL2)GetProcAddress(module, (LPCSTR)100);
    CALL5 audio = (CALL5)GetProcAddress(module, "XInputGetAudioDeviceIds");
    CALL3 sound = (CALL3)GetProcAddress(module, "XInputGetDSoundAudioDeviceGuids");
    DWORD got;
    line(name, user);
    fill();
    got = caps(user, 0, room);
    call("caps0", got, 24);
    fill();
    got = caps(user, 1, room);
    call("caps1", got, 24);
    fill();
    got = caps(user, 2, room);
    call("caps2", got, 24);
    if (battery != NULL) {
        fill();
        got = battery(user, 0, room);
        call("battery0", got, 4);
        fill();
        got = battery(user, 1, room);
        call("battery1", got, 4);
        fill();
        got = battery(user, 2, room);
        call("battery2", got, 4);
    }
    if (hidden != NULL) {
        fill();
        got = hidden(user, room);
        if (got == 0) {
            *(DWORD *)room -= base;
        }
        call("hidden", got, 24);
    }
    if (audio != NULL) {
        DWORD a = 8;
        DWORD b = 8;
        fill();
        got = audio(user, room, &a, room + 32, &b);
        call("audio", got, 40);
        line("audio.a", a);
        line("audio.b", b);
    }
    if (sound != NULL) {
        fill();
        got = sound(user, (DWORD)room, room + 16);
        call("sound", got, 36);
    }
    fill();
    *(DWORD *)room = 0x20001000;
    got = ((CALL2)GetProcAddress(module, "XInputSetState"))(user, room);
    call("set", got, 4);
    fill();
    *(DWORD *)room = 0;
    got = ((CALL2)GetProcAddress(module, "XInputSetState"))(user, room);
    call("set0", got, 4);
    fill();
    got = ((CALL2)GetProcAddress(module, "XInputGetState"))(user, NULL);
    call("state.null", got, 4);
    fill();
    result("set.null", user, ((CALL2)GetProcAddress(module, "XInputSetState"))(user, NULL));
}

static void send(void *pad, const char *name, unsigned short buttons, BYTE lt, BYTE rt, short lx, short ly, short rx, short ry) {
    put("-- ");
    put(name);
    put("\r\n");
    pad_send(pad, buttons, lt, rt, lx, ly, rx, ry);
    Sleep(60);
    state("state", 0);
    if (GetProcAddress(module, "XInputGetKeystroke") != NULL) {
        stroke("stroke", 0);
    }
}

static void version(const char *name) {
    static const short edges[] = {7849, 7850, 8689, 8690, 16383, 16384, 32767, -7849, -7850, -8689, -8690, -32768};
    static const BYTE pulls[] = {29, 30, 31, 128, 255};
    static const unsigned short keys[] = {1, 2, 4, 8, 0x10, 0x20, 0x40, 0x80, 0x100, 0x200, 0x400, 0x800, 0x1000, 0x2000, 0x4000, 0x8000, 5, 9, 6, 10, 0x3001, 3, 12};
    ENABLE enable;
    void *pad;
    void *second;
    DWORD i;
    put("==== ");
    put(name);
    put("\r\n");
    module = LoadLibraryA(name);
    if (module == NULL) {
        put("missing\r\n");
        return;
    }
    base = 0xFFFFFFFF;
    state("before", 0);
    pad = pad_plug();
    Sleep(3500);
    state("fresh0", 0);
    state("fresh1", 1);
    state("fresh2", 2);
    state("fresh3", 3);
    rest("rest", 0);
    if (GetProcAddress(module, "XInputGetKeystroke") != NULL) {
        stroke("stroke.fresh", 0);
        stroke("stroke.any", 0xFF);
    }
    for (i = 0; i < sizeof keys / sizeof keys[0]; i++) {
        line("key", keys[i]);
        send(pad, "press", keys[i], 0, 0, 0, 0, 0, 0);
        send(pad, "release", 0, 0, 0, 0, 0, 0, 0);
    }
    for (i = 0; i < sizeof pulls / sizeof pulls[0]; i++) {
        line("pull", pulls[i]);
        send(pad, "left", 0, pulls[i], 0, 0, 0, 0, 0);
        send(pad, "both", 0, pulls[i], pulls[i], 0, 0, 0, 0);
        send(pad, "right", 0, 0, pulls[i], 0, 0, 0, 0);
        send(pad, "none", 0, 0, 0, 0, 0, 0, 0);
    }
    for (i = 0; i < sizeof edges / sizeof edges[0]; i++) {
        short e = edges[i];
        line("edge", (DWORD)(int)e);
        send(pad, "lx", 0, 0, 0, e, 0, 0, 0);
        send(pad, "centre", 0, 0, 0, 0, 0, 0, 0);
        send(pad, "ly", 0, 0, 0, 0, e, 0, 0);
        send(pad, "lxly", 0, 0, 0, e, e, 0, 0);
        send(pad, "centre", 0, 0, 0, 0, 0, 0, 0);
        send(pad, "rx", 0, 0, 0, 0, 0, e, 0);
        send(pad, "rxry", 0, 0, 0, 0, 0, e, e);
        send(pad, "centre", 0, 0, 0, 0, 0, 0, 0);
    }
    put("-- repeat\r\n");
    if (GetProcAddress(module, "XInputGetKeystroke") != NULL) {
        pad_send(pad, 0x1000, 0, 0, 0, 0, 0, 0);
        for (i = 0; i < 100; i++) {
            DWORD got;
            Sleep(10);
            fill();
            got = ((CALL3)GetProcAddress(module, "XInputGetKeystroke"))(0xFF, 0, room);
            if (got == 0) {
                line("tick", i);
                call("held", got, 8);
            }
        }
        pad_send(pad, 0, 0, 0, 0, 0, 0, 0);
        Sleep(60);
        stroke("up.any", 0xFF);
    }
    enable = (ENABLE)GetProcAddress(module, "XInputEnable");
    if (enable != NULL) {
        pad_send(pad, 0x1001, 40, 50, 20000, -20000, 1, -1);
        Sleep(60);
        state("held", 0);
        fill();
        enable(FALSE);
        line("off.error", GetLastError());
        state("off", 0);
        stroke("off.stroke", 0);
        rest("off.rest", 0);
        pad_send(pad, 0x2000, 0, 0, 0, 0, 0, 0);
        Sleep(60);
        state("off.changed", 0);
        fill();
        enable(TRUE);
        line("on.error", GetLastError());
        state("on", 0);
        stroke("on.stroke", 0);
        pad_send(pad, 0, 0, 0, 0, 0, 0, 0);
        Sleep(60);
    }
    second = pad_plug();
    Sleep(3500);
    state("two.0", 0);
    state("two.1", 1);
    pad_unplug(pad);
    Sleep(1500);
    state("gone.0", 0);
    state("gone.1", 1);
    rest("gone.rest", 0);
    if (GetProcAddress(module, "XInputGetKeystroke") != NULL) {
        stroke("gone.stroke", 0);
        stroke("gone.any", 0xFF);
    }
    pad_unplug(second);
    Sleep(1500);
    state("none.0", 0);
    state("none.1", 1);
}

void entry(void) {
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    if (bus_open()) {
        version("xinput1_4.dll");
        version("xinput9_1_0.dll");
        version("xinput1_3.dll");
    }
    put("padx: end\r\n");
    ExitProcess(42);
}
