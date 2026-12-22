/* Exploratory probe: DirectShow FilterGraph playing a silent MIDI file. No notes: makes no sound. */
#include <windows.h>
#include <stdio.h>
#include <string.h>
typedef unsigned char u8;
static const GUID CLSID_GRAPH={0xe436ebb3,0x524f,0x11ce,{0x9f,0x53,0,0x20,0xaf,0x0b,0xa7,0x70}};
#define DS(n) {0x56a80000u|n,0x0ad4,0x11ce,{0xb0,0x3a,0,0x20,0xaf,0x0b,0xa7,0x70}}
static const GUID IGB=DS(0x68a9),IMC=DS(0x68b1),IME=DS(0x68b6),IMEX=DS(0x68c0),IBA=DS(0x68b3),IVW=DS(0x68b4),IMP=DS(0x68b2),IBV=DS(0x68b5);
static const GUID IMS={0x36b73880,0xc2c8,0x11cf,{0x8b,0x46,0,0x80,0x5f,0x6c,0xef,0x60}};
static const GUID IUNK={0,0,0,{0xc0,0,0,0,0,0,0,0x46}};
static const GUID IDISP={0x20400,0,0,{0xc0,0,0,0,0,0,0,0x46}};
#define C(o,i,T) ((T)(*(void***)(o))[i])
typedef HRESULT(WINAPI*F1)(void*);typedef HRESULT(WINAPI*F2)(void*,void*);typedef HRESULT(WINAPI*F2L)(void*,long);
typedef HRESULT(WINAPI*F3)(void*,const void*,void*);typedef HRESULT(WINAPI*FW)(void*,long,long*);
typedef HRESULT(WINAPI*FE)(void*,long*,LONG_PTR*,LONG_PTR*,long);typedef HRESULT(WINAPI*FF)(void*,long,LONG_PTR,LONG_PTR);
#define R(name,expr) do{SetLastError(1234);HRESULT h_=(expr);DWORD e_=GetLastError();printf("%s=%08lx err=%lu\n",name,(unsigned long)h_,e_);}while(0)
static LARGE_INTEGER fq;static double now(void){LARGE_INTEGER t;QueryPerformanceCounter(&t);return 1000.0*t.QuadPart/fq.QuadPart;}
static void *qi(void*o,const GUID*g,const char*n){void*p=(void*)0xCCCCCCCC;SetLastError(1234);HRESULT h=C(o,0,F3)(o,g,&p);DWORD e=GetLastError();unsigned long r=C(o,1,F1)(o);C(o,2,F1)(o);printf("qi.%s=%08lx null=%d refs=%lu err=%lu\n",n,h,p==0,h?0:r-1,e);return h?0:p;}
static void rel(void*o,const char*n){SetLastError(1234);unsigned long r=C(o,2,F1)(o);printf("release.%s=%lu err=%lu\n",n,r,GetLastError());}
static void wfile(const char*n,const u8*d,int l){FILE*f=fopen(n,"wb");fwrite(d,1,l,f);fclose(f);}
static void full(const char*n,WCHAR*w){WCHAR r[64];MultiByteToWideChar(CP_ACP,0,n,-1,r,64);GetFullPathNameW(r,MAX_PATH,w,NULL);}
#define WC(name,ev,ms) do{long c=0x7777;double a=now();SetLastError(1234);HRESULT h=C(ev,9,FW)(ev,ms,&c);DWORD e=GetLastError();printf("%s wait(%ld)=%08lx code=%lx err=%lu took=%.1f\n",name,(long)(ms),h,c,e,now()-a);}while(0)
static void state(void*mc,const char*n){long s=0x7777;SetLastError(1234);HRESULT h=C(mc,10,FW)(mc,0,&s);printf("%s state=%08lx s=%lx err=%lu\n",n,h,s,GetLastError());}
static void length_of(void*g,const char*n){void*p,*s;double d=-1;LONGLONG t=-1;if(!C(g,0,F3)(g,&IMP,&p)){HRESULT h=C(p,7,F2)(p,&d);printf("%s position.duration=%08lx %.7f\n",n,h,d);C(p,2,F1)(p);}
 if(!C(g,0,F3)(g,&IMS,&s)){HRESULT h=C(s,10,F2)(s,&t);printf("%s seeking.duration=%08lx %lld\n",n,h,t);C(s,2,F1)(s);}}
static void vol(void*g,const char*n){void*a;long v=0x7777;static const long vs[]={0,-1,-600,-2500,-9999,-10000,-10001,1,(long)0x80000000};int i;if(C(g,0,F3)(g,&IBA,&a)){puts("no basic audio");return;}
 long first=0;HRESULT h=C(a,8,F2)(a,&v);printf("%s get_Volume=%08lx %ld\n",n,h,v);first=v;
 for(i=0;i<9;i++){SetLastError(1234);h=C(a,7,F2L)(a,vs[i]);DWORD e=GetLastError();v=0x7777;HRESULT k=C(a,8,F2)(a,&v);printf("%s put_Volume(%ld)=%08lx err=%lu get=%08lx %ld\n",n,vs[i],h,e,k,v);}
 v=0x7777;h=C(a,10,F2)(a,&v);printf("%s get_Balance=%08lx %ld\n",n,h,v);h=C(a,9,F2L)(a,0);printf("%s put_Balance(0)=%08lx\n",n,h);
 if(first!=0x7777)C(a,7,F2L)(a,first);C(a,2,F1)(a);}
static void play(const char*label,const char*file){void*g=0,*mc=0,*ev=0;WCHAR w[MAX_PATH];double a,b;long c;int i;printf("--- %s\n",label);full(file,w);
 if(CoCreateInstance(&CLSID_GRAPH,0,1,&IGB,&g))return;mc=qi(g,&IMC,"control");ev=qi(g,&IME,"event");
 a=now();R("renderfile",C(g,13,F3)(g,w,NULL));printf("render took=%.1f\n",now()-a);length_of(g,label);state(mc,"before");WC("before",ev,4);
 a=now();SetLastError(1234);HRESULT h=C(mc,7,F1)(mc);DWORD e=GetLastError();b=now();printf("run=%08lx err=%lu took=%.1f\n",h,e,b-a);state(mc,"running");WC("running",ev,0);WC("running",ev,4);
 for(i=0;i<2000;i++){c=0x7777;HRESULT k=C(ev,9,FW)(ev,4,&c);if(k!=(HRESULT)0x80004004){printf("completed=%08lx code=%lx since_run_start=%.1f since_run_end=%.1f polls=%d\n",k,c,now()-a,now()-b,i);break;}}
 WC("after",ev,4);state(mc,"after");R("run.again",C(mc,7,F1)(mc));WC("again",ev,4);state(mc,"again");
 R("stop",C(mc,9,F1)(mc));state(mc,"stopped");WC("stopped",ev,4);R("stop.again",C(mc,9,F1)(mc));
 R("run.third",C(mc,7,F1)(mc));Sleep(50);R("pause",C(mc,8,F1)(mc));state(mc,"paused");WC("paused",ev,4);R("run.resume",C(mc,7,F1)(mc));a=now();c=0x7777;h=C(ev,9,FW)(ev,-1,&c);printf("infinite=%08lx code=%lx took=%.1f\n",h,c,now()-a);
 R("stop",C(mc,9,F1)(mc));rel(mc,"control");rel(ev,"event");printf("delete.while.open=%d\n",DeleteFileA(file)?0:(int)GetLastError());rel(g,"graph");printf("delete=%d\n",DeleteFileA(file)?0:(int)GetLastError());}
/* MIDI files without any note */
static const u8 A[]={'M','T','h','d',0,0,0,6,0,0,0,1,1,0xe0,'M','T','r','k',0,0,0,5,0x83,0x60,0xff,0x2f,0};
static const u8 B[]={'M','T','h','d',0,0,0,6,0,1,0,2,1,0xe0,'M','T','r','k',0,0,0,11,0,0xff,0x51,3,0x0f,0x42,0x40,0,0xff,0x2f,0,'M','T','r','k',0,0,0,5,0x83,0x60,0xff,0x2f,0};
static const u8 D[]={'M','T','h','d',0,0,0,6,0,0,0,1,1,0xe0,'M','T','r','k',0,0,0,9,0x81,0x70,0xb0,7,0,0x85,0x50,0xff,0x2f,0};
static const u8 T[]={'M','T','h','d',0,0,0,6,0,0,0,1,1,0xe0,'M','T','r','k',0,0,0,12,0x83,0x60,0xff,0x51,3,0x03,0xd0,0x90,0x83,0x60,0xff,0x2f,0};
static const u8 S[]={'M','T','h','d',0,0,0,6,0,0,0,1,0xe7,40,'M','T','r','k',0,0,0,5,0x83,0x74,0xff,0x2f,0};
static const u8 Z[]={'M','T','h','d',0,0,0,6,0,0,0,1,1,0xe0,'M','T','r','k',0,0,0,4,0,0xff,0x2f,0};
static const u8 J[]={'n','o','t',' ','m','i','d','i',0,1,2,3,4,5,6,7,8,9,10,11,12,13,14,15,16,17,18,19,20};
int main(void){void*g=0,*mc=0,*ev=0,*p;WCHAR w[MAX_PATH];char d[MAX_PATH];setvbuf(stdout,0,_IONBF,0);QueryPerformanceFrequency(&fq);
 wfile("pa.mid",A,sizeof A);wfile("pb.mid",B,sizeof B);wfile("pd.mid",D,sizeof D);wfile("pt.mid",T,sizeof T);wfile("ps.mid",S,sizeof S);wfile("pz.mid",Z,sizeof Z);wfile("pj.mid",J,sizeof J);wfile("pj.xyz",J,sizeof J);wfile("pa.xyz",A,sizeof A);
 printf("CoInitialize=%08lx midiOutGetNumDevs=%u\n",CoInitialize(0),midiOutGetNumDevs());
 puts("--- empty graph");CoCreateInstance(&CLSID_GRAPH,0,1,&IGB,&g);mc=qi(g,&IMC,"control");ev=qi(g,&IME,"event");
 {static const GUID*gs[]={&IMEX,&IBA,&IVW,&IMP,&IBV,&IMS,&IDISP,&IUNK};static const char*ns[]={"eventex","basicaudio","videowindow","position","basicvideo","seeking","dispatch","unknown"};int i;for(i=0;i<8;i++){p=qi(g,gs[i],ns[i]);if(p){void*q=0;C(ev,0,F3)(ev,gs[i],&q);printf("  same.graph=%d same.control=%d same.event=%d stable=%d\n",p==g,p==mc,p==ev,p==q);if(q)C(q,2,F1)(q);C(p,2,F1)(p);}}}
 vol(g,"empty");state(mc,"empty");WC("empty",ev,4);R("empty.stop",C(mc,9,F1)(mc));R("empty.run",C(mc,7,F1)(mc));state(mc,"empty.run");WC("empty.run",ev,4);R("empty.stop2",C(mc,9,F1)(mc));
 full("absent.mid",w);R("render.absent",C(g,13,F3)(g,w,NULL));full("pj.mid",w);R("render.junk.mid",C(g,13,F3)(g,w,NULL));full("pj.xyz",w);R("render.junk.xyz",C(g,13,F3)(g,w,NULL));R("render.null",C(g,13,F3)(g,NULL,NULL));
 rel(mc,"control");rel(ev,"event");rel(g,"graph");
 play("A half second","pa.mid");play("B tempo in track 1, 1 s","pb.mid");play("D trailing silence, controller at 0.25 s, end at 1 s","pd.mid");play("T tempo change 0.5+0.25","pt.mid");play("S smpte 25fps x40, 0.5 s","ps.mid");play("Z zero length","pz.mid");
 /* volume with a rendered file, twice render, midi in unknown extension, relative path */
 puts("--- rendered");wfile("pa.mid",A,sizeof A);CoCreateInstance(&CLSID_GRAPH,0,1,&IGB,&g);mc=qi(g,&IMC,"control");ev=qi(g,&IME,"event");R("render.relative",C(g,13,F3)(g,L"pa.mid",NULL));vol(g,"rendered");
 R("run",C(mc,7,F1)(mc));vol(g,"running");{int i;for(i=0;i<12;i++){long c=0x7777;LONG_PTR x=0x7777,y=0x7777;HRESULT h=C(ev,8,FE)(ev,&c,&x,&y,700);printf("getevent=%08lx code=%lx p1=%lx p2=%lx\n",h,c,(long)x,(long)y);if(h)break;C(ev,12,FF)(ev,c,x,y);}}
 WC("complete.taken",ev,4);R("stop",C(mc,9,F1)(mc));R("run2",C(mc,7,F1)(mc));vol(g,"run2");puts("release while running");rel(ev,"event");rel(mc,"control");rel(g,"graph");
 CoCreateInstance(&CLSID_GRAPH,0,1,&IGB,&g);full("pa.xyz",w);R("render.midi.xyz",C(g,13,F3)(g,w,NULL));full("pa.mid",w);R("render.second",C(g,13,F3)(g,w,NULL));rel(g,"graph");
 {static const char*fs[]={"pa.mid","pb.mid","pd.mid","pt.mid","ps.mid","pz.mid","pj.mid","pj.xyz","pa.xyz"};int i;for(i=0;i<9;i++)DeleteFileA(fs[i]);}
 (void)d;CoUninitialize();return 0;}
