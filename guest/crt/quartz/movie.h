/*
 * 一つの動画 (MPEG-1 のシステムストリーム) を源から描き手まで流す部品: 分け手の入口のピン、映像の復号器とその出口のピン、音の描き手。
 * 分けることと復号は互換層 (crates/sake/src/win/quartz/movie.rs) がして、ここは流れ (ピンの約束・スレッド・時刻) だけを持つ。
 *
 * スレッドは三つ。読み手は源から決まった大きさずつ読んで互換層へ渡し、映像は復号した絵を描き手の入れ物へ書いて渡し、音は DirectSound の
 * 輪のバッファを埋める。
 */
#ifndef SAKE_QUARTZ_MOVIE_H
#define SAKE_QUARTZ_MOVIE_H
#include "graph.h"

#define HEADER_ROOM 140
/* 読み込んだ頭と終わりから分かること (互換層の MpegFacts が書く)。 */
typedef struct {
    DWORD ready;              /* 続きを読まずに答えられるか。 */
    DWORD pictures;           /* 映像があるか。 */
    DWORD width, height;
    DWORD bit_rate;           /* 並びの頭に書かれた、一秒のビット数。 */
    DWORD time_code;          /* 最初の絵の組の頭の時刻の符号。 */
    DWORD sounds;             /* 音があるか。 */
    DWORD rate, channels;
    DWORD tail;               /* 長さを知るために読む、終わりの塊のバイト数。 */
    TIME period;              /* 一枚の時間。 */
    TIME length;              /* 全体の長さ。 */
    DWORD header_size;        /* 映像の並びの頭と、その大きさ。 */
    BYTE header[HEADER_ROOM];
} FACTS;
/* 互換層の復号の答え。 */
typedef enum { WANTS_MORE, MADE_ONE, AT_END, AT_CUT } PROGRESS;

IMPORT DWORD WINAPI MpegOpen(void);
IMPORT void WINAPI MpegClose(DWORD stream);
IMPORT void WINAPI MpegFeed(DWORD stream, const BYTE *data, DWORD size);
IMPORT void WINAPI MpegEnd(DWORD stream);
IMPORT void WINAPI MpegTail(DWORD stream, const BYTE *data, DWORD size);
IMPORT void WINAPI MpegRewind(DWORD stream);
IMPORT void WINAPI MpegFacts(DWORD stream, FACTS *facts);
IMPORT BOOL WINAPI MpegFull(DWORD stream);
IMPORT PROGRESS WINAPI MpegDecode(DWORD stream, TIME *from);
/* `bytes` バイトの絵を `period` ごとに流す、一秒のビット数。 */
IMPORT DWORD WINAPI MpegBitRate(DWORD bytes, DWORD period);
IMPORT void WINAPI MpegDraw(DWORD stream, DWORD bits, BYTE *out);
IMPORT PROGRESS WINAPI MpegSound(DWORD stream, BYTE *out, DWORD size, DWORD *written);

/* 動画の部品の面。 */
typedef enum { PART_IN, PART_IN_QUALITY, PART_IN_SAMPLES, PART_SPLITTER, PART_SPLIT, PART_OUT, PART_OUT_SEEKING, PART_OUT_QUALITY, PART_DECODER, PART_SOUND, PARTS } PART_KIND;
typedef struct { void *const *table; MOVIE *movie; } PART;
#define MOVIE_OF(self) (((PART *)(self))->movie)

/* 音の描き手。 */
typedef struct {
    void *device, *buffer;
    DWORD ring;               /* 輪のバッファの大きさ (一秒)。 */
    DWORD filled, played;     /* 流れの初めからのバイト。 */
    DWORD cursor;             /* 最後に見た再生の位置。 */
    DWORD total;              /* 流れの全体のバイト (終わりまで埋めてから)。 */
    BOOL ended, told;         /* 終わりまで埋めたか、終わりを告げたか。 */
    LONG volume, balance;
    HANDLE thread, fed, kicked, primed;
} SOUND;

struct MOVIE {
    PART part[PARTS];
    LONG refs;
    GRAPH *graph;
    DWORD stream;
    FACTS facts;

    MEDIA given;              /* 源が渡した型。 */
    void *source, *reader, *reading; /* つないだ源のピン、その IAsyncReader、読む入れ物。 */
    TIME size;                /* 源の大きさ (バイト)。 */
    HANDLE read_thread, drained;

    void *target, *input, *pool; /* 描き手のピン、その IMemInputPin、描き手と決めた入れ物。 */
    MEDIA type;               /* 描き手と決めた形と、その出す順の番号。 */
    DWORD offer;
    HANDLE picture_thread, picture_fed;

    SOUND sound;
    HANDLE quit;              /* 全てのスレッドをやめさせる合図。 */
    BOOL flowing;             /* スレッドが動いているか。 */
};

#endif
