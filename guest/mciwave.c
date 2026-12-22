/*
 * MCI で WAVE を鳴らす文字列と番号の命令 (winmm の mciSendStringA/W・mciSendCommandA/W・mciGetDeviceIDA/W・mciGetErrorStringW) の
 * 縦断シナリオ。古い体験版は、効果音を "open x.wav type waveaudio alias se" で開いて "play se" で鳴らす。
 *
 * 書くもの: 命令ごとの答え・最後のエラー・答えの文字列、時の単位を替えた長さと位置、終わりまで待つ再生の後の位置、知らせのメッセージ。
 * 鳴っている途中の位置は、装置の都合で変わるので書かない。
 */
#include "winmm.h"
#include "out.h"

IMPORT DWORD WINAPI mciSendStringA(const char *command, char *answer, UINT size, HWND callback);
IMPORT DWORD WINAPI mciSendStringW(const WORD *command, WORD *answer, UINT size, HWND callback);
IMPORT DWORD WINAPI mciSendCommandA(UINT device, UINT msg, DWORD flags, void *params);
IMPORT DWORD WINAPI mciSendCommandW(UINT device, UINT msg, DWORD flags, void *params);
IMPORT UINT WINAPI mciGetDeviceIDA(const char *name);
IMPORT UINT WINAPI mciGetDeviceIDW(const WORD *name);
IMPORT BOOL WINAPI mciGetErrorStringW(DWORD error, WORD *text, UINT size);
IMPORT HANDLE WINAPI CreateFileA(const char *name, DWORD access, DWORD share, void *security, DWORD disposition, DWORD flags, HANDLE pattern);
IMPORT BOOL WINAPI DeleteFileA(const char *name);

#define MARK 1234u
#define FRAMES 2000

static WORD heard;
static DWORD notices;

static void answer(const char *name, DWORD got) {
    DWORD error = GetLastError();
    put(name);
    put("=");
    put_hex(got);
    put(" error=");
    put_hex(error);
}

static void end(void) {
    put("\r\n");
}

static void widen(WORD *to, const char *from) {
    while ((*to++ = (BYTE)*from++) != 0) {
    }
}

static void send(const char *command, HWND window) {
    char text[64];
    int i;
    for (i = 0; i < 64; i++) {
        text[i] = 'Z';
    }
    put("[");
    put(command);
    put("]");
    SetLastError(MARK);
    answer(" result", mciSendStringA(command, text, 63, window));
    text[63] = 0;
    put(" answer=");
    put(text);
    end();
}

static void send_wide(const char *command, UINT size) {
    WORD wide[128];
    WORD text[64];
    char piece[2];
    int i;
    for (i = 0; i < 64; i++) {
        text[i] = 'Z';
    }
    widen(wide, command);
    put("W[");
    put(command);
    put("]");
    SetLastError(MARK);
    answer(" result", mciSendStringW(wide, text, size, NULL));
    put(" answer=");
    piece[1] = 0;
    for (i = 0; i < 20 && text[i] != 0; i++) {
        piece[0] = (char)text[i];
        put(piece);
    }
    end();
}

static void write_wave(const char *name, WORD channels, DWORD rate, WORD bits, DWORD frames) {
    static BYTE file[44 + FRAMES * 4];
    DWORD *words = (DWORD *)(void *)file;
    WORD *halves = (WORD *)(void *)file;
    WORD align = (WORD)(channels * bits / 8);
    DWORD bytes = frames * align;
    DWORD done;
    DWORD i;
    HANDLE handle;
    words[0] = 0x46464952;
    words[1] = 36 + bytes;
    words[2] = 0x45564157;
    words[3] = 0x20746D66;
    words[4] = 16;
    halves[10] = 1;
    halves[11] = channels;
    words[6] = rate;
    words[7] = rate * align;
    halves[16] = align;
    halves[17] = bits;
    words[9] = 0x61746164;
    words[10] = bytes;
    for (i = 0; i < bytes; i++) {
        file[44 + i] = bits == 8 ? 0x80 : 0;
    }
    handle = CreateFileA(name, 0x40000000u, 0, NULL, 2, 0x80, NULL);
    WriteFile(handle, file, 44 + bytes, &done, NULL);
    CloseHandle(handle);
}

static void statuses(void) {
    send("status se length", NULL);
    send("status se position", NULL);
    send("status se mode", NULL);
    send("status se ready", NULL);
    send("status se time format", NULL);
}

static LRESULT CALLBACK proc(HWND hwnd, UINT msg, WPARAM wparam, LPARAM lparam) {
    if (msg == 0x3B9) {
        heard = (WORD)wparam;
        notices++;
        put(" notify=");
        put_hex((DWORD)wparam);
        put(" device=");
        put_hex((DWORD)(lparam != 0));
        end();
        return 0;
    }
    return DefWindowProcA(hwnd, msg, wparam, lparam);
}

IMPORT void WINAPI Sleep(DWORD ms);

static void pump(DWORD tries) {
    MSG msg;
    DWORD before = notices;
    for (; tries != 0 && notices == before; tries--) {
        while (PeekMessageA(&msg, NULL, 0, 0, PM_REMOVE)) {
            DispatchMessageA(&msg);
        }
        Sleep(10);
    }
}

static void command(const char *name, UINT device, UINT msg, DWORD flags, DWORD *params, DWORD count, int wide) {
    DWORD i;
    SetLastError(MARK);
    answer(name, wide ? mciSendCommandW(device, msg, flags, params) : mciSendCommandA(device, msg, flags, params));
    for (i = 0; i < count; i++) {
        put(i == 0 ? " params=" : ",");
        put_hex(params[i]);
    }
    end();
}

static void status(const char *name, UINT device, DWORD item, DWORD flags) {
    DWORD params[4] = {0, 0x55555555, 0, 0};
    params[2] = item;
    command(name, device, 0x814, flags, params, 4, 0);
}

void entry(void) {
    static const char *const formats[] = {"milliseconds", "samples", "bytes", "ms", "frames", "tmsf"};
    static const DWORD items[] = {1, 2, 3, 4, 5, 6, 7, 8, 9, 0x4001, 0x4002, 0x4003, 0x4004, 0x4005, 0x4006, 0x4007, 0x4008};
    static const DWORD abilities[] = {1, 2, 3, 4, 5, 6, 7, 8, 9, 0x4001, 0x4002};
    char line_text[96];
    WNDCLASSA wc = {0};
    WORD wide[300];
    WORD wide_name[16];
    HWND window;
    DWORD params[8];
    UINT device;
    DWORD i;
    DWORD k;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("mciwave: start\r\n");
    wc.proc = proc;
    wc.class_name = "mciwave";
    RegisterClassA(&wc);
    window = CreateWindowExA(0, "mciwave", "", 0, 0, 0, 10, 10, NULL, NULL, NULL, NULL);
    write_wave("mciwave1.wav", 1, 8000, 8, FRAMES);
    write_wave("mciwave2.wav", 2, 22050, 16, FRAMES);
    send("open mciwave1.wav type waveaudio alias se", NULL);
    send("open mciwave1.wav type waveaudio alias se", NULL);
    statuses();
    for (i = 0; i < 6; i++) {
        for (k = 0; k < 96; k++) {
            line_text[k] = 0;
        }
        for (k = 0; k < 19; k++) {
            line_text[k] = "set se time format "[k];
        }
        for (k = 0; formats[i][k] != 0; k++) {
            line_text[19 + k] = formats[i][k];
        }
        send(line_text, NULL);
        send("status se length", NULL);
    }
    send("set se time format milliseconds", NULL);
    send("seek se to 100", NULL);
    send("status se position", NULL);
    send("seek se to end", NULL);
    send("status se position", NULL);
    send("seek se to 1000", NULL);
    send("seek se to start", NULL);
    send("play se wait", NULL);
    statuses();
    send("play se from 50 to 100 wait", NULL);
    send("status se position", NULL);
    send("play se from 100 to 50 wait", NULL);
    send("play se from 0 to 1000 wait", NULL);
    send("play se from 0 notify", window);
    pump(200);
    send("play se from 0 notify", window);
    send("play se from 0 notify", window);
    pump(200);
    pump(200);
    send("play se from 0 notify", window);
    send("stop se", NULL);
    pump(200);
    send("status se mode", NULL);
    send("play se from 0", NULL);
    send("pause se", NULL);
    send("status se mode", NULL);
    send("pause se", NULL);
    send("resume se", NULL);
    send("status se mode", NULL);
    send("stop se", NULL);
    send("resume se", NULL);
    send("stop se notify", window);
    pump(200);
    send("status se volume", NULL);
    send("setaudio se volume to 500", NULL);
    send("status se channels", NULL);
    send("status se bitspersample", NULL);
    send("status se samplespersec", NULL);
    send("status se number of tracks", NULL);
    send("status se media present", NULL);
    send("status se current track", NULL);
    send("status se length track 1", NULL);
    send("status se start position", NULL);
    send("status se bogus", NULL);
    send("capability se can play", NULL);
    send("capability se can record", NULL);
    send("capability se device type", NULL);
    send("capability se has audio", NULL);
    send("capability se has video", NULL);
    send("capability se uses files", NULL);
    send("capability se compound device", NULL);
    send("info se product", NULL);
    send("info se file", NULL);
    send("play se repeat", NULL);
    send("play", NULL);
    send("bogus se", NULL);
    send("", NULL);
    send("window se state show", NULL);
    send("SET SE TIME FORMAT MS", NULL);
    send_wide("status se length", 64);
    send_wide("status se length", 3);
    send_wide("status se length", 0);
    send_wide("status none length", 64);
    send_wide("open mciwave2.wav type waveaudio alias second", 64);
    send_wide("status second length", 64);
    widen(wide_name, "second");
    device = mciGetDeviceIDA("se");
    SetLastError(MARK);
    answer("id.first", mciGetDeviceIDA("se"));
    end();
    SetLastError(MARK);
    answer("id.second", mciGetDeviceIDW(wide_name));
    end();
    SetLastError(MARK);
    answer("id.upper", mciGetDeviceIDA("SE"));
    end();
    SetLastError(MARK);
    answer("id.none", mciGetDeviceIDA("none"));
    end();
    SetLastError(MARK);
    answer("id.all", mciGetDeviceIDA("all"));
    end();
    for (i = 0; i < sizeof items / sizeof items[0]; i++) {
        status("status", device, items[i], 0x100);
    }
    status("status.track", device, 1, 0x110);
    status("status.start", device, 2, 0x300);
    status("status.noflag", device, 1, 0);
    for (i = 0; i < sizeof abilities / sizeof abilities[0]; i++) {
        params[0] = 0;
        params[1] = 0x55555555;
        params[2] = abilities[i];
        command("ability", device, 0x80B, 0x100, params, 3, 0);
    }
    command("status.null", device, 0x814, 0x100, NULL, 0, 0);
    command("play.null", device, 0x806, 2, NULL, 0, 0);
    command("stop.null", device, 0x808, 0, NULL, 0, 0);
    params[0] = 0;
    params[1] = 0;
    params[2] = 100;
    command("play.range", device, 0x806, 0xE, params, 3, 0);
    status("status.position", device, 2, 0x100);
    params[1] = 50;
    command("seek", device, 0x807, 8, params, 2, 0);
    status("status.position", device, 2, 0x100);
    command("seek.start", device, 0x807, 0x100, params, 1, 0);
    command("seek.end", device, 0x807, 0x200, params, 1, 0);
    command("seek.none", device, 0x807, 0, params, 1, 0);
    params[1] = 9;
    params[2] = 0;
    command("set.samples", device, 0x80D, 0x400, params, 3, 0);
    status("status.length", device, 1, 0x100);
    params[1] = 77;
    command("set.bad", device, 0x80D, 0x400, params, 3, 0);
    command("set.none", device, 0x80D, 0, params, 3, 0);
    command("bogus", device, 0x9FF, 0, params, 0, 0);
    command("no.device", 99, 0x808, 0, params, 0, 0);
    params[0] = (DWORD)window;
    command("play.notify", device, 0x806, 1, params, 1, 0);
    pump(200);
    command("close.wide", device, 0x804, 0, NULL, 0, 1);
    command("close.closed", device, 0x804, 0, NULL, 0, 0);
    params[0] = 0;
    params[1] = 0;
    params[2] = 522;
    params[3] = (DWORD)"mciwave1.wav";
    params[4] = 0;
    command("open.typeid", 0, 0x803, 0x3200, params, 2, 0);
    command("close", params[1], 0x804, 0, NULL, 0, 0);
    params[1] = 0;
    params[2] = (DWORD)"waveaudio";
    command("open.typename", 0, 0x803, 0x2200, params, 2, 0);
    command("close", params[1], 0x804, 0, NULL, 0, 0);
    params[1] = 0;
    command("open.byname", 0, 0x803, 0x200, params, 2, 0);
    command("close", params[1], 0x804, 0, NULL, 0, 0);
    params[1] = 0;
    params[3] = (DWORD)"missing.wav";
    command("open.missing", 0, 0x803, 0x2200, params, 2, 0);
    params[2] = (DWORD)"nodevice";
    params[3] = (DWORD)"mciwave1.wav";
    command("open.nodevice", 0, 0x803, 0x2200, params, 2, 0);
    send("open mciwave1.wav alias plain", NULL);
    send("play plain wait", NULL);
    send("close plain", NULL);
    send("open missing.wav type waveaudio alias gone", NULL);
    send("open mciwave1.wav type nodevice alias gone", NULL);
    send("open mciwave1.wav type waveaudio", NULL);
    send("status mciwave1.wav length", NULL);
    send("close mciwave1.wav", NULL);
    send("play mciwave1.wav wait", NULL);
    send("open \"mciwave1.wav\" type waveaudio alias \"two words\"", NULL);
    send("status \"two words\" length", NULL);
    send("close all", NULL);
    send("status second length", NULL);
    send("open waveaudio alias empty", NULL);
    send("status empty length", NULL);
    send("close empty", NULL);
    for (i = 0; i < 300; i++) {
        wide[i] = 0xCCCC;
    }
    SetLastError(MARK);
    answer("wide.error", (DWORD)mciGetErrorStringW(0x107, wide, 300));
    for (i = 0; i < 300 && wide[i] != 0 && wide[i] != 0xCCCC; i++) {
    }
    put(" length=");
    put_hex(i);
    end();
    SetLastError(MARK);
    answer("wide.error.none", (DWORD)mciGetErrorStringW(1, wide, 300));
    end();
    wide[5] = 0xCCCC;
    SetLastError(MARK);
    answer("wide.error.short", (DWORD)mciGetErrorStringW(0x107, wide, 5));
    put(" last=");
    put_hex(wide[4]);
    put_hex(wide[5]);
    end();
    DestroyWindow(window);
    DeleteFileA("mciwave1.wav");
    DeleteFileA("mciwave2.wav");
    put("mciwave: end\r\n");
    ExitProcess(42);
}
