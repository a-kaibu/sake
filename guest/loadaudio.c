/*
 * x3daudio1_7.dll・xaudio2_8.dll・xaudio2_9.dll を名前で読み込んだ直後の最後のエラーと、一緒に読み込まれる DLL。測り方と行の読み方は
 * guest/loadset.h。x3daudio1_7.dll は Windows に付かないので、CI の Windows で測る (.github/actions/windows-machine が取り出す)。
 */
#include "out.h"

/* 初めの三つが測る DLL、後は guest/loaddx.c の一覧から、最後のエラーを分ける DLL を選んだもの。 */
static const char *const NAMES[] = {
    "x3daudio1_7.dll", "xaudio2_8.dll", "xaudio2_9.dll", "advapi32.dll", "combase.dll", "comctl32.dll", "d3d9.dll", "dinput8.dll", "dsound.dll",
    "gdi32.dll", "imm32.dll", "ole32.dll", "oleaut32.dll", "quartz.dll", "shcore.dll", "shell32.dll", "shlwapi.dll", "user32.dll", "version.dll",
    "winmm.dll", "ws2_32.dll", "wtsapi32.dll",
};
#define MEASURED 3u
#define ENDING "loadaudio: end\r\n"

static const char *const BESIDE[] = {
    "advapi32.dll", "avrt.dll", "bcrypt.dll", "bcryptprimitives.dll", "cfgmgr32.dll", "combase.dll", "cryptbase.dll", "devobj.dll", "gdi32.dll",
    "gdi32full.dll", "imm32.dll", "kernel.appcore.dll", "ksuser.dll", "mfplat.dll", "mmdevapi.dll", "msacm32.dll", "msvcp_win.dll", "msvcrt.dll",
    "ole32.dll", "oleaut32.dll", "powrprof.dll", "profapi.dll", "propsys.dll", "psapi.dll", "rpcrt4.dll", "rtworkq.dll", "sechost.dll", "shcore.dll",
    "shlwapi.dll", "ucrtbase.dll", "umpdc.dll", "user32.dll", "win32u.dll", "windows.storage.dll", "winmm.dll", "winmmbase.dll", "wintrust.dll",
    "x3daudio1_7.dll", "xaudio2_8.dll", "xaudio2_9.dll",
};

#include "loadset.h"
