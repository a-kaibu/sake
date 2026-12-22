/*
 * waveOut の装置の説明・音量・番号・メッセージ (winmm の waveOutGetDevCapsA/W・waveOutGetVolume・waveOutSetVolume・waveOutGetID・
 * waveOutMessage・waveOutGetErrorTextW) の縦断シナリオ。古い体験版は、起動のときに装置の説明を読み、音量を waveOutSetVolume で変える。
 *
 * 書くもの: 装置の番号・開いたハンドル・外れた値ごとの答えと最後のエラー、WAVEOUTCAPS のバイト (装置の名前は長さだけ)、音量の丸めと、
 * 装置とハンドルのどちらから変えた音量がどちらに見えるか。
 */
#include "winmm.h"
#include "out.h"

IMPORT MMRESULT WINAPI waveOutGetDevCapsA(DWORD_PTR device, void *caps, UINT size);
IMPORT MMRESULT WINAPI waveOutGetDevCapsW(DWORD_PTR device, void *caps, UINT size);
IMPORT MMRESULT WINAPI waveOutGetVolume(HWAVEOUT wave, DWORD *volume);
IMPORT MMRESULT WINAPI waveOutSetVolume(HWAVEOUT wave, DWORD volume);
IMPORT MMRESULT WINAPI waveOutGetID(HWAVEOUT wave, UINT *id);
IMPORT MMRESULT WINAPI waveOutMessage(HWAVEOUT wave, UINT msg, DWORD_PTR one, DWORD_PTR two);
IMPORT MMRESULT WINAPI waveOutGetErrorTextW(MMRESULT error, WORD *text, UINT size);

#define MARK 1234u

static void answer(const char *name, DWORD got) {
    DWORD error = GetLastError();
    put(name);
    put("=");
    put_hex(got);
    put(" error=");
    put_hex(error);
}

static void value(const char *name, DWORD number) {
    put(name);
    put("=");
    put_hex(number);
}

static void end(void) {
    put("\r\n");
}

static void caps(const char *name, DWORD_PTR device, UINT size, int wide) {
    BYTE bytes[96];
    UINT full = wide ? 84 : 52;
    UINT touched = 0;
    UINT i;
    MMRESULT got;
    for (i = 0; i < sizeof bytes; i++) {
        bytes[i] = 0xCC;
    }
    SetLastError(MARK);
    got = wide ? waveOutGetDevCapsW(device, bytes, size) : waveOutGetDevCapsA(device, bytes, size);
    answer(name, got);
    value(" size", size);
    for (i = 0; i < sizeof bytes; i++) {
        if (bytes[i] != 0xCC) {
            touched = i + 1;
        }
    }
    value(" touched", touched);
    if (got == 0 && size >= full) {
        value(" ids", *(DWORD *)(void *)bytes);
        value(" version", *(DWORD *)(void *)(bytes + 4));
        value(" formats", *(DWORD *)(void *)(bytes + full - 12));
        value(" channels", *(DWORD *)(void *)(bytes + full - 8));
        value(" support", *(DWORD *)(void *)(bytes + full - 4));
        for (i = 0; wide ? *(WORD *)(void *)(bytes + 8 + 2 * i) != 0 : bytes[8 + i] != 0; i++) {
        }
        value(" named", (DWORD)(i != 0));
    }
    end();
}

static void show(const char *name, HWAVEOUT wave) {
    DWORD volume = 0x55555555;
    SetLastError(MARK);
    answer(name, waveOutGetVolume(wave, &volume));
    value(" volume", volume);
    end();
}

static void change(const char *name, HWAVEOUT wave, DWORD volume) {
    SetLastError(MARK);
    answer(name, waveOutSetVolume(wave, volume));
    value(" asked", volume);
    end();
}

static void identify(const char *name, HWAVEOUT wave) {
    UINT id = 0x55555555;
    SetLastError(MARK);
    answer(name, waveOutGetID(wave, &id));
    value(" id", id);
    end();
}

static void message(const char *name, HWAVEOUT wave, UINT msg) {
    DWORD one = 0x55555555;
    DWORD two = 0x55555555;
    SetLastError(MARK);
    answer(name, waveOutMessage(wave, msg, (DWORD_PTR)&one, (DWORD_PTR)&two));
    value(" msg", msg);
    value(" one", one);
    value(" two", two);
    end();
}

static void text(MMRESULT error, UINT size) {
    WORD wide[300];
    char piece[2];
    UINT i;
    for (i = 0; i < 300; i++) {
        wide[i] = 0xCCCC;
    }
    SetLastError(MARK);
    answer("text", waveOutGetErrorTextW(error, wide, size));
    value(" code", error);
    value(" size", size);
    put(" ");
    piece[1] = 0;
    for (i = 0; i < 300 && wide[i] != 0 && wide[i] != 0xCCCC; i++) {
        piece[0] = wide[i] < 0x80 ? (char)wide[i] : '?';
        put(piece);
    }
    value(" length", i);
    end();
}

void entry(void) {
    static const DWORD volumes[] = {0, 0xFFFFFFFFu, 0x0000FFFFu, 0xFFFF0000u, 0x80008000u, 0x7FFF7FFFu, 0x12345678u, 0x00010001u, 0x01000100u, 0x00FF00FFu, 0x40004000u, 0xC000C000u, 0x20002000u, 0x33333333u, 0xFFFFFFFFu};
    static const UINT messages[] = {0, 3, 4, 5, 0x10, 0x15, 0x17, 0x80D, 0x80C, 0x815, 0x4000, 0xFFFF};
    WAVEFORMATEX format = {1, 2, 44100, 176400, 4, 16, 0};
    HWAVEOUT wave = NULL;
    HWAVEOUT other = NULL;
    DWORD i;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("waveinfo: start\r\n");
    value("devices", waveOutGetNumDevs());
    end();
    caps("caps", 0, 52, 0);
    caps("caps.mapper", WAVE_MAPPER, 52, 0);
    caps("caps.past", waveOutGetNumDevs(), 52, 0);
    caps("caps.short", 0, 51, 0);
    caps("caps.few", 0, 10, 0);
    caps("caps.one", 0, 1, 0);
    caps("caps.zero", 0, 0, 0);
    caps("caps.long", 0, 96, 0);
    caps("wide.caps", 0, 84, 1);
    caps("wide.caps.mapper", WAVE_MAPPER, 84, 1);
    caps("wide.caps.past", waveOutGetNumDevs(), 84, 1);
    caps("wide.caps.short", 0, 83, 1);
    caps("wide.caps.few", 0, 10, 1);
    caps("wide.caps.zero", 0, 0, 1);
    caps("wide.caps.long", 0, 96, 1);
    SetLastError(MARK);
    answer("caps.null", waveOutGetDevCapsA(0, NULL, 52));
    end();
    SetLastError(MARK);
    answer("wide.caps.null", waveOutGetDevCapsW(0, NULL, 84));
    end();
    show("volume.first", (HWAVEOUT)0);
    show("volume.mapper", (HWAVEOUT)WAVE_MAPPER);
    show("volume.past", (HWAVEOUT)5);
    change("change.past", (HWAVEOUT)5, 0);
    change("change.mapper", (HWAVEOUT)WAVE_MAPPER, 0x80008000u);
    show("volume.after.mapper", (HWAVEOUT)0);
    SetLastError(MARK);
    answer("volume.null", waveOutGetVolume((HWAVEOUT)0, NULL));
    end();
    for (i = 0; i < sizeof volumes / sizeof volumes[0]; i++) {
        change("change", (HWAVEOUT)0, volumes[i]);
        show(" volume", (HWAVEOUT)0);
    }
    identify("id.device", (HWAVEOUT)0);
    identify("id.mapper", (HWAVEOUT)WAVE_MAPPER);
    identify("id.past", (HWAVEOUT)5);
    SetLastError(MARK);
    answer("open", waveOutOpen(&wave, 0, &format, 0, 0, CALLBACK_NULL));
    end();
    SetLastError(MARK);
    answer("open.mapper", waveOutOpen(&other, WAVE_MAPPER, &format, 0, 0, CALLBACK_NULL));
    end();
    caps("caps.handle", (DWORD_PTR)wave, 52, 0);
    identify("id.handle", wave);
    identify("id.handle.mapper", other);
    SetLastError(MARK);
    answer("id.noout", waveOutGetID(wave, NULL));
    end();
    show("handle.volume", wave);
    for (i = 0; i < sizeof volumes / sizeof volumes[0]; i++) {
        change("handle.change", wave, volumes[i]);
        show(" handle.volume", wave);
    }
    change("handle.change", wave, 0x40002000u);
    show(" other", other);
    show(" device", (HWAVEOUT)0);
    change("device.change", (HWAVEOUT)0, 0x60006000u);
    show(" handle", wave);
    show(" other", other);
    change("mapper.change", other, 0x10001000u);
    show(" handle", wave);
    show(" device", (HWAVEOUT)0);
    for (i = 0; i < sizeof messages / sizeof messages[0]; i++) {
        message("message.device", (HWAVEOUT)0, messages[i]);
        message("message.handle", wave, messages[i]);
    }
    message("message.mapper", (HWAVEOUT)WAVE_MAPPER, 0x815);
    message("message.past", (HWAVEOUT)5, 0x815);
    waveOutClose(other);
    waveOutClose(wave);
    show("volume.closed", (HWAVEOUT)0);
    SetLastError(MARK);
    answer("reopen", waveOutOpen(&wave, 0, &format, 0, 0, CALLBACK_NULL));
    end();
    show("volume.reopened", wave);
    waveOutClose(wave);
    change("restore", (HWAVEOUT)0, 0xFFFFFFFFu);
    show("volume.last", (HWAVEOUT)0);
    text(0, 256);
    text(2, 256);
    text(2, 10);
    text(2, 1);
    text(2, 0);
    text(32, 256);
    text(33, 256);
    text(36, 256);
    text(999, 256);
    SetLastError(MARK);
    answer("text.null", waveOutGetErrorTextW(2, NULL, 256));
    end();
    put("waveinfo: end\r\n");
    ExitProcess(42);
}
