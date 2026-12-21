#include <windows.h>
#include <stdio.h>
#include <string.h>
static FILE *f;
static void rec(const char *tag,const void*p,unsigned n){unsigned t=(unsigned)strlen(tag);fwrite(&t,4,1,f);fwrite(tag,1,t,f);fwrite(&n,4,1,f);fwrite(p,1,n,f);}
#define MSG "\x82\x6c\x82\x72\x20\x83\x53\x83\x56\x83\x62\x83\x4e"
static const char *G="\x82\xb1\x82\xcc\x83\x51\x81\x5b\x83\x80\x82\xcd\x82\x50\x82\x57\x8d\xce\x96\xa2\x96\x9e\x8b\xd6\x8e\x7e\x82\xc5\x82\xb7\x81\x42\x82\xdc\x82\xbd\x81\x41\x95\x73\x89\xf5\x82\xc8\x97\xbd\x90\x4a\x83\x56\x83\x93\x82\xaa\x93\x6f\x8f\xea\x82\xb5\x82\xb2\x92\x8d\x88\xd3\x82\xad\x82\xbe\x82\xb3\x82\xa2\x92\x86\x82\xc9\x8d\x73\x82\xed\x82\xea\x82\xc4\x82\xe9\x88\xd7\x82\xf0\x90\x5e\x8e\x97\x82\xc6\x96\x40\x97\xa5\x8f\x88\x94\xb1";
static HFONT mk(int h,int w,int wt,int q){return CreateFontA(h,w,0,0,wt,0,0,0,SHIFTJIS_CHARSET,0,0,q,FIXED_PITCH,MSG);}
static HFONT sy(const char*n,int h,int wt){return CreateFontA(h,0,0,0,wt,0,0,0,DEFAULT_CHARSET,0,0,0,FIXED_PITCH,n);}
static void draw(const char*tag,HFONT ft,const char*s,int n,int W,int H,int x,int y,COLORREF fg,COLORREF bg,int mode,COLORREF base,int bpp){
 HDC dc=CreateCompatibleDC(0);BITMAPINFO bi={{sizeof(BITMAPINFOHEADER),W,-H,1,bpp,0}};unsigned char*p;HBITMAP b=CreateDIBSection(dc,&bi,0,(void**)&p,0,0);
 int B=bpp/8,st=(W*B+3)&~3,i,j;HGDIOBJ ob=SelectObject(dc,b),of=SelectObject(dc,ft);
 for(j=0;j<H;j++)for(i=0;i<W;i++){unsigned char*q=p+j*st+i*B;if(B==2){q[0]=0;q[1]=0;continue;}q[0]=GetBValue(base);q[1]=GetGValue(base);q[2]=GetRValue(base);if(B==4)q[3]=0x5a;}
 SetTextColor(dc,fg);SetBkColor(dc,bg);SetBkMode(dc,mode);TextOutA(dc,x,y,s,n);GdiFlush();
 {char t[200];sprintf(t,"%s W=%d H=%d x=%d y=%d fg=%06x bg=%06x mode=%d base=%06x bpp=%d",tag,W,H,x,y,(unsigned)fg,(unsigned)bg,mode,(unsigned)base,bpp);rec(t,p,st*H);}
 SelectObject(dc,ob);SelectObject(dc,of);DeleteObject(b);DeleteDC(dc);}
int main(void){int i,k,n=(int)strlen(G)/2;char t[128];f=fopen("out.bin","wb");
 for(i=0;i<3;i++){static const char*fn[]={"syn60.ttf","syn59.ttf","syn126.ttf"};printf("add %d\n",AddFontResourceExA(fn[i],FR_PRIVATE,0));}
 {HFONT a=sy("SakeSyn60",60,400),b=sy("SakeSyn59",60,700),c=sy("SakeSyn126",128,700);
  for(i=0;i<90;i++){char ch=(char)(33+i);sprintf(t,"syn h=60 wt=400 i=%d",i);draw(t,a,&ch,1,40,70,8,4,0xffffff,0,1,0,24);
   sprintf(t,"syn h=60 wt=700 i=%d",i);draw(t,b,&ch,1,40,70,8,4,0xffffff,0,1,0,24);
   if(i>=15){sprintf(t,"syn h=128 wt=700 i=%d",i);draw(t,c,&ch,1,48,140,8,4,0xffffff,0,1,0,24);}}
  for(i=0;i<256;i++){char ch=36;static const COLORREF bs[]={0,0xffffff,0x808080,0x404040};for(k=0;k<4;k++){sprintf(t,"col i=%d k=%d",i,k);draw(t,a,&ch,1,40,40,8,-24,RGB(i,i,i),0,1,bs[k],24);}}}
 {static const int hs[]={21,22,23,25,26,27,28,29,30,31,33,35,37,39,42,44,46,47,49,51,52,53,54,55,56,58,59,61,62,63,66,68,70,75,79,85,90,95,99,101,102};static const char*c3="\x8d\xce\x82\xcc\x89\xf5";int wt;
  for(k=0;k<41;k++)for(wt=400;wt<=700;wt+=300){HFONT ft=mk(hs[k],0,wt,0);for(i=0;i<3;i++){sprintf(t,"size h=%d wt=%d i=%d",hs[k],wt,i);draw(t,ft,c3+2*i,2,hs[k]+20,hs[k]+8,8,4,0xffffff,0,2,0,24);}DeleteObject(ft);}}
 {int wt;for(wt=100;wt<=900;wt+=50){HFONT ft=mk(60,30,wt,0);sprintf(t,"weight wt=%d",wt);draw(t,ft,"\x8d\xce",2,92,68,16,4,0xffffff,0,2,0,24);DeleteObject(ft);}
  for(wt=400;wt<=700;wt+=300)for(k=0;k<7;k++){HFONT ft=mk(60,30,wt,k);sprintf(t,"qual wt=%d q=%d",wt,k);draw(t,ft,"\x8d\xce",2,92,68,16,4,0xffffff,0,2,0,24);DeleteObject(ft);}}
 {int wt;for(wt=400;wt<=700;wt+=300){HFONT ft=mk(60,30,wt,0);
   for(i=0;i<n;i++){sprintf(t,"box wt=%d c=%02x%02x",wt,(unsigned char)G[2*i],(unsigned char)G[2*i+1]);draw(t,ft,G+2*i,2,92,68,16,4,0x102030,0x302010,2,0xffffff,24);}
   for(i=33;i<127;i++){char ch=(char)i;sprintf(t,"box wt=%d c=%02x",wt,i);draw(t,ft,&ch,1,92,68,16,4,0x102030,0x302010,2,0xffffff,24);}
   draw("str",ft,"\x82\xb1\x82\xcc\x20Wg\x81\x5b",9,300,68,16,4,0x102030,0x302010,2,0xffffff,24);
   draw("strx",ft,"\x82\xb1\x82\xcc\x20Wg\x81\x5b",9,100,40,-25,-10,0x102030,0x302010,2,0xffffff,24);
   draw("strt",ft,"\x82\xb1\x82\xcc\x20Wg\x81\x5b",9,100,40,-25,-10,0x102030,0x302010,1,0xffffff,24);
   draw("b32o",ft,"\x82\xb1\x82\xcc",4,140,68,8,4,0x102030,0x302010,2,0x90a0b0,32);draw("b32t",ft,"\x82\xb1\x82\xcc",4,140,68,8,4,0x102030,0x302010,1,0x90a0b0,32);
   draw("b16o",ft,"\x82\xb1\x82\xcc",4,140,68,8,4,0x102030,0xffffff,2,0,16);draw("b16t",ft,"\x82\xb1\x82\xcc",4,140,68,8,4,0xffffff,0x302010,1,0,16);
   DeleteObject(ft);}}
 fclose(f);return 0;}
