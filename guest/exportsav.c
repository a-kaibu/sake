/*
 * 後から測った DLL の export の名前を全て書くゲスト。読み方と形は guest/exports.c と同じで、体験版 35b2 の音の部品 (FMOD) が読み込む
 * avrt.dll を測る。sake の GetProcAddress は、この golden に載る名前だけを在るものとして扱う。
 */
#define EXPORTS_NAME "exportsav"
static const char *const dlls[] = {
    "avrt.dll",
};
#include "exports.c"
