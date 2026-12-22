/*
 * guest/exports.c と同じ書き方で、XAudio2 と X3DAudio と XAPOFX の DLL が export する名前を全て書くゲスト。guest/exports.golden と
 * 別の時に測ったので別の golden に置く。
 */
#define EXPORTS_NAME "exportsxaudio"
static const char *const dlls[] = {
    "x3daudio1_7.dll",
    "xapofx1_5.dll",
    "xaudio2_7.dll",
    "xaudio2_8.dll",
    "xaudio2_9.dll",
};
#include "exports.c"
