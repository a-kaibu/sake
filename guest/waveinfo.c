/*
 * waveOut の装置の説明・音量・番号・メッセージ (winmm の waveOutGetDevCapsA/W・waveOutGetVolume・waveOutSetVolume・waveOutGetID・
 * waveOutMessage・waveOutGetErrorTextW) の縦断シナリオ。古い体験版は、起動のときに装置の説明を読み、音量を waveOutSetVolume で変える。
 *
 * ミキサーの音量のコントロールも同じ大きさを読み書きする。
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
IMPORT UINT WINAPI mixerOpen(void **mixer, UINT id, DWORD callback, DWORD instance, DWORD flags);
IMPORT UINT WINAPI mixerClose(void *mixer);
IMPORT UINT WINAPI mixerGetControlDetailsA(void *mixer, void *details, DWORD flags);
IMPORT UINT WINAPI mixerSetControlDetails(void *mixer, void *details, DWORD flags);

IMPORT void WINAPI Sleep(DWORD ms);

#define MARK 1234u

/*
 * x64 の Windows は、装置の番号を渡す音量の呼び出し (ミキサーの装置へ変えた後) が成功で最後のエラーを 0 にするかが、同じ仮想機の像でも
 * 走らせるたびに違う (CI の run 52980451412・52989286360 は 1234 のまま、他の run は 0)。その範囲の成功は、どちらでも同じ字を書く。
 * 32 ビットは 0 に固定して照らす。
 */
static int unsteady __attribute__((unused));

static void answer(const char *name, DWORD got) {
    DWORD error = GetLastError();
    put(name);
    put("=");
    put_hex(got);
    put(" error=");
#ifdef _WIN64
    if (unsteady && got == 0 && (error == 0 || error == MARK)) {
        put("either");
        return;
    }
#endif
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
    /* A 版の名前の終わりの 0 より後は、Windows では呼ぶたびに変わる積んだままの値。 */
    for (i = 8; !wide && i < full - 12 && bytes[i] != 0; i++) {
    }
    for (; !wide && i < full - 12; i++) {
        bytes[i] = bytes[i] == 0xCC ? 0xCC : 0;
    }
    if (got == 0 && size >= full) {
        value(" ids", *(DWORD *)(void *)bytes);
        value(" version", *(DWORD *)(void *)(bytes + 4));
        value(" formats", *(DWORD *)(void *)(bytes + full - 12));
        value(" channels", *(WORD *)(void *)(bytes + full - 8));
        value(" support", *(DWORD *)(void *)(bytes + full - 4));
        put(" name=\"");
        for (i = 0; i < 32; i++) {
            char piece[2];
            WORD unit = wide ? *(WORD *)(void *)(bytes + 8 + 2 * i) : bytes[8 + i];
            if (unit == 0) {
                break;
            }
            piece[0] = unit < 0x80 ? (char)unit : '?';
            piece[1] = 0;
            put(piece);
        }
        put("\"");
        value(" length", i);
        if (wide) {
            value(" reserved", *(WORD *)(void *)(bytes + full - 6));
        }
    } else if (touched != 0) {
        put(" words");
        for (i = 0; i < full / 4; i++) {
            put(i == 0 ? "=" : ",");
            put_hex(*(DWORD *)(void *)(bytes + 4 * i));
        }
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

/* ミキサーの音量のコントロール (番号 2・4・6) を読むか変える。ミキサーは NULL (装置の番号 0) か開いた HMIXER。 */
static UINT control(void *mixer, DWORD id, DWORD *number, int set) {
    /* x64 の MIXERCONTROLDETAILS は 32 バイトで、番地の欄は 8 バイトの境目にある。 */
#ifdef _WIN64
    DWORD details[8] = {32, 0, 1, 0, 0, 4, 0, 0};
    details[6] = (DWORD)(__SIZE_TYPE__)number;
    details[7] = (DWORD)((__SIZE_TYPE__)number >> 32);
#else
    DWORD details[6] = {24, 0, 1, 0, 4, 0};
    details[5] = (DWORD)(__SIZE_TYPE__)number;
#endif
    details[1] = id;
    return set ? mixerSetControlDetails(mixer, details, 0) : mixerGetControlDetailsA(mixer, details, 0);
}

static void controls(const char *name, void *mixer) {
    DWORD id;
    put(name);
    for (id = 2; id <= 6; id += 2) {
        DWORD number = 0x55555555;
        value(" got", control(mixer, id, &number, 0));
        value(" level", number);
    }
    end();
}

/* 音量とミキサーは同じ一つの大きさ。 */
static void mix(void) {
    static const DWORD volumes[] = {0x40008000u, 0x20001000u, 0x00004000u, 0};
    void *mixer = NULL;
    DWORD i;
    controls("mixer.first", NULL);
    for (i = 0; i < sizeof volumes / sizeof volumes[0]; i++) {
        change("mixer.change", (HWAVEOUT)0, volumes[i]);
        controls(" controls", NULL);
    }
    value("mixer.open", mixerOpen(&mixer, 0, 0, 0, 0));
    end();
    for (i = 1; i <= 3; i++) {
        DWORD number = 0x2000u * i;
        change("mixer.uneven", (HWAVEOUT)0, 0x30006000u);
        value(" set", control(i == 1 ? NULL : mixer, 2 * i, &number, 1));
        end();
        show(" volume", (HWAVEOUT)0);
        controls(" controls", mixer);
    }
    value("mixer.close", mixerClose(mixer));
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
    static const UINT messages[] = {0, 3, 4, 5, 0x10, 0x15, 0x17, 0x80D, 0x815, 0x4000, 0xFFFF};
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
    caps("caps.short", 0, 40, 0);
    caps("caps.few", 0, 10, 0);
    caps("caps.one", 0, 1, 0);
    caps("caps.zero", 0, 0, 0);
    caps("wide.caps", 0, 84, 1);
    caps("wide.caps.mapper", WAVE_MAPPER, 84, 1);
    caps("wide.caps.past", waveOutGetNumDevs(), 84, 1);
    caps("wide.caps.short", 0, 83, 1);
    caps("wide.caps.few", 0, 10, 1);
    caps("wide.caps.zero", 0, 0, 1);
    SetLastError(MARK);
    answer("caps.null", waveOutGetDevCapsA(0, NULL, 52));
    end();
    SetLastError(MARK);
    answer("wide.caps.null", waveOutGetDevCapsW(0, NULL, 84));
    end();
    caps("caps.again", 0, 52, 0);
    caps("wide.caps.odd", 0, 7, 1);
    caps("wide.caps.half", 0, 40, 1);
    caps("wide.caps.negative", (DWORD_PTR)-2, 84, 1);
    caps("wide.caps.mapper.short", WAVE_MAPPER, 83, 1);
    caps("wide.caps.past.short", 5, 83, 1);
    caps("wide.caps.past.zero", 5, 0, 1);
    caps("caps.past.zero", 5, 0, 0);
    SetLastError(MARK);
    answer("caps.null.zero", waveOutGetDevCapsA(0, NULL, 0));
    end();
    SetLastError(MARK);
    answer("wide.caps.null.zero", waveOutGetDevCapsW(0, NULL, 0));
    end();
    SetLastError(MARK);
    answer("caps.null.past", waveOutGetDevCapsA(5, NULL, 52));
    end();
    SetLastError(MARK);
    answer("volume.null.past", waveOutGetVolume((HWAVEOUT)5, NULL));
    end();
    show("volume.first", (HWAVEOUT)0);
    show("volume.mapper", (HWAVEOUT)WAVE_MAPPER);
    show("volume.past", (HWAVEOUT)5);
    change("change.past", (HWAVEOUT)5, 0);
    unsteady = 1;
    change("change.mapper", (HWAVEOUT)WAVE_MAPPER, 0x80008000u);
    show("volume.after.mapper", (HWAVEOUT)0);
    SetLastError(MARK);
    answer("volume.null", waveOutGetVolume((HWAVEOUT)0, NULL));
    end();
    for (i = 0; i < sizeof volumes / sizeof volumes[0]; i++) {
        change("change", (HWAVEOUT)0, volumes[i]);
        show(" volume", (HWAVEOUT)0);
    }
    unsteady = 0;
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
    caps("caps.handle.again", (DWORD_PTR)wave, 52, 0);
    caps("caps.handle.mapper", (DWORD_PTR)other, 52, 0);
    caps("caps.device.open", 0, 52, 0);
    caps("wide.caps.handle", (DWORD_PTR)wave, 84, 1);
    caps("wide.caps.device.open", 0, 84, 1);
    caps("caps.past.open", 5, 52, 0);
    caps("wide.caps.past.open", 5, 84, 1);
    caps("wide.caps.short.open", 0, 40, 1);
    caps("wide.caps.short.handle", (DWORD_PTR)wave, 40, 1);
    caps("wide.caps.short.handle.mapper", (DWORD_PTR)other, 40, 1);
    identify("id.handle", wave);
    identify("id.handle.mapper", other);
    SetLastError(MARK);
    answer("id.device.noout", waveOutGetID((HWAVEOUT)0, NULL));
    end();
    SetLastError(MARK);
    answer("id.noout", waveOutGetID(wave, NULL));
    end();
    unsteady = 1;
    show("handle.volume", wave);
    unsteady = 0;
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
#ifdef _WIN64
        /* x64 の Windows は、WAVEHDR を指さない引数の番号 5 の呼び出しでアクセス違反になり、そこから先を記録できないので呼ばない。 */
        if (messages[i] == 5) {
            continue;
        }
#endif
        message("message.device", (HWAVEOUT)0, messages[i]);
        message("message.handle", wave, messages[i]);
    }
    message("message.mapper", (HWAVEOUT)WAVE_MAPPER, 0x815);
    message("message.past", (HWAVEOUT)5, 0x815);
    message("message.past", (HWAVEOUT)5, 0x80D);
    message("message.other", other, 0x10);
    message("message.other", other, 3);
    waveOutClose(other);
    waveOutClose(wave);
    caps("caps.closed", 0, 52, 0);
    identify("id.closed", wave);
    show("volume.closed.handle", wave);
    show("volume.closed", (HWAVEOUT)0);
    SetLastError(MARK);
    answer("reopen", waveOutOpen(&wave, 0, &format, 0, 0, CALLBACK_NULL));
    end();
    message("message.reopened", wave, 0x10);
    show("volume.reopened", wave);
    waveOutClose(wave);
    SetLastError(MARK);
    answer("reopen", waveOutOpen(&wave, 0, &format, 0, 0, CALLBACK_NULL));
    end();
    show("volume.device.first", (HWAVEOUT)0);
    show(" handle", wave);
    show(" handle", wave);
    show(" device", (HWAVEOUT)0);
    waveOutClose(wave);
    message("message.closed", wave, 3);
    change("change.closed", wave, 0);
    mix();
    change("restore", (HWAVEOUT)0, 0xFFFFFFFFu);
    show("volume.last", (HWAVEOUT)0);
    /* 成功した呼び出しが最後のエラーを 0 にするかは、同じ呼び出しを繰り返すと変わるか。 */
    for (i = 0; i < 8; i++) {
        change("probe.change", (HWAVEOUT)0, 0x80008000u);
        show("probe.volume", (HWAVEOUT)0);
        show("probe.again", (HWAVEOUT)0);
        if (i % 3 == 2) {
            Sleep(3000);
        }
    }
    text(0, 256);
    text(2, 256);
    text(2, 10);
    text(2, 1);
    text(2, 0);
    text(32, 256);
    text(33, 256);
    text(36, 256);
    text(999, 1);
    text(999, 0);
    text(999, 256);
    SetLastError(MARK);
    answer("text.null", waveOutGetErrorTextW(2, NULL, 256));
    end();
    put("waveinfo: end\r\n");
    ExitProcess(42);
}
