/*
 * フィルタグラフ (CLSID_FilterGraph) の持つもの。
 *
 * 音楽 (MIDI) は互換層のフィルタグラフ (`song`) に任せ、フィルタを足して作る動画はここで持つ。一つのグラフはどちらか一方だけを
 * 鳴らす。
 *
 * 錠は二つ。`lock` はフィルタの並びと状態を守り、フィルタの方法を呼ぶ間も持つ (描き手の Receive のスレッドはこの錠を取らない)。
 * `notice_lock` は知らせの並びを守り、どのスレッドからも短く取る。
 */
#ifndef SAKE_QUARTZ_GRAPH_H
#define SAKE_QUARTZ_GRAPH_H

typedef struct GRAPH GRAPH;
typedef struct MOVIE MOVIE;

/* グラフの面。IGraphBuilder と IFilterGraph、IMediaEvent と IMediaEventEx は一つのポインタ。 */
typedef enum { FACE_BUILDER, FACE_CONTROL, FACE_EVENT, FACE_SEEKING, FACE_AUDIO, FACE_FILTER, FACE_SINK, FACE_UNKNOWN, FACES } FACE_KIND;
typedef struct { void *const *table; GRAPH *graph; } FACE;
#define GRAPH_OF(self) (((FACE *)(self))->graph)

/* 互換層の音楽のグラフの面。 */
typedef enum { SONG_BUILDER, SONG_CONTROL, SONG_EVENT, SONG_AUDIO, SONG_FACES } SONG_KIND;

/* 足されたフィルタ (新しい順)。 */
typedef struct MEMBER {
    struct MEMBER *next;
    void *filter;
} MEMBER;

/* FILTER_STATE。 */
typedef enum { STOPPED, PAUSED, RUNNING } STATE;

/* 音楽のグラフの IMediaEventEx::SetNotifyWindow。 */
#define SET_WINDOW(event, window, message, data) (((HRESULT(WINAPI *)(void *, HWND, LONG, LONG))SLOT(event, 13))(event, window, message, data))
/* 音楽のグラフの IMediaEventEx::SetNotifyFlags。 */
#define SET_FLAGS(event, flags) (((HRESULT(WINAPI *)(void *, DWORD))SLOT(event, 14))(event, flags))

struct GRAPH {
    FACE face[FACES];
    LONG refs;
    void *song[SONG_FACES];

    CRITICAL_SECTION lock;
    MEMBER *filters;
    DWORD named;            /* 名前の無いフィルタにつけた番号。 */
    MOVIE *movie;
    STATE state;
    BOOL rolling;           /* 全てのフィルタへ Run を伝え終えたか。 */
    BOOL ran;               /* 前に止まっていたときから、一度でも走ったか。 */
    void *clock;
    BOOL clock_chosen;      /* 時計を決めたか (SetSyncSource か、初めの再生)。 */
    BOOL own_clock;         /* その時計を、初めの再生でグラフが自分で選んだか。 */
    BOOL sorted;            /* 流れを用意するときに、フィルタを描き手から源への順に並べたか。 */
    TIME start;             /* 流れの時刻 0 の、時計の時刻。 */
    TIME reached;           /* 止めた所の流れの時刻。 */
    HANDLE starter;         /* 描き手の用意を待って Run を伝えるスレッド。 */
    HANDLE cancelled;       /* starter をやめさせる合図。 */

    CRITICAL_SECTION notice_lock;
    struct NOTICE *notices;
    HANDLE noticed;
    HWND window;
    UINT message;
    LONG message_data;
    DWORD renderers, done;  /* 描き手の数と、終わりを告げた描き手の数。 */
    BOOL completed;
    DWORD notify_flags;     /* SetNotifyFlags の旗 (音楽のグラフ)。 */
};

/* グラフの面と、足されたフィルタへ引く面の IID。 */
static const GUID IID_IFilterGraph = STREAM_IID(0x56A8689F);
static const GUID IID_IGraphBuilder = STREAM_IID(0x56A868A9);
static const GUID IID_IMediaFilter = STREAM_IID(0x56A86899);
static const GUID IID_IMediaControl = STREAM_IID(0x56A868B1);
static const GUID IID_IMediaEvent = STREAM_IID(0x56A868B6);
static const GUID IID_IMediaEventEx = STREAM_IID(0x56A868C0);
static const GUID IID_IMediaEventSink = STREAM_IID(0x56A868A2);
static const GUID IID_IBasicAudio = STREAM_IID(0x56A868B3);
static const GUID IID_IMediaSeeking = SEEK_IID(0x36B73880);
/* フィルタグラフが答えないと測った IID。 */
static const GUID IID_IDispatch = {0x00020400, 0, 0, {0xC0, 0, 0, 0, 0, 0, 0, 0x46}};
static const GUID IID_IDirectSound = {0x279AFA83, 0x4981, 0x11CE, {0xA5, 0x21, 0x00, 0x20, 0xAF, 0x0B, 0xE5, 0x60}};

static HRESULT WINAPI graph_query(void *self, const GUID *iid, void **out);
static DWORD WINAPI graph_add(void *self);
static DWORD WINAPI graph_release(void *self);
static void *song_face(GRAPH *graph, SONG_KIND kind);

#endif
