/*
 * guest/exports.c と同じ書き方で、dinput.dll と dinput8.dll が export する名前を全て書くゲスト (体験版 9ecf は dinput.dll を
 * 読み込んで DirectInputCreateA を GetProcAddress で引く)。guest/exports.golden と別の時に測ったので別の golden に置く。
 */
#define EXPORTS_NAME "exportsdi"
static const char *const dlls[] = {
    "dinput.dll",
    "dinput8.dll",
};
#include "exports.c"
