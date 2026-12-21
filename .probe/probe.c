#include <windows.h>
#include <stdio.h>
#include <string.h>
static FILE *f;
static void rec(const char *tag,const void*p,unsigned n){unsigned t=(unsigned)strlen(tag);fwrite(&t,4,1,f);fwrite(tag,1,t,f);fwrite(&n,4,1,f);fwrite(p,1,n,f);}
static const char *G="\x82\xb1\x82\xcc\x83\x51\x81\x5b\x83\x80\x82\xcd\x82\x50\x82\x57\x8d\xce\x96\xa2\x96\x9e\x8b\xd6\x8e\x7e\x82\xc5\x82\xb7\x81\x42\x82\xdc\x82\xbd\x81\x41\x95\x73\x89\xf5\x82\xc8\x97\xbd\x90\x4a\x83\x56\x83\x93\x82\xaa\x93\x6f\x8f\xea\x82\xb5\x82\xb2\x92\x8d\x88\xd3\x82\xad\x82\xbe\x82\xb3\x82\xa2\x92\x86\x82\xc9\x8d\x73\x82\xed\x82\xea\x82\xc4\x82\xe9\x88\xd7\x82\xf0\x90\x5e\x8e\x97\x82\xc6\x96\x40\x97\xa5\x8f\x88\x94\xb1";
static HFONT mk(int h,int w,int wt,int q){return CreateFontA(h,w,0,0,wt,0,0,0,SHIFTJIS_CHARSET,0,0,q,FIXED_PITCH,"\x82\x6c\x82\x72\x20\x83\x53\x83\x56\x83\x62\x83\x4e");}
static void draw(const char*tag,HFONT ft,const char*s,int n,int W,int H,int x,int y,COLORREF fg,COLORREF bg,int mode,COLORREF base){
 HDC dc=CreateCompatibleDC(0);BITMAPINFO bi={{sizeof(BITMAPINFOHEADER),W,-H,1,24,0}};unsigned char*p;HBITMAP b=CreateDIBSection(dc,&bi,0,(void**)&p,0,0);
 int st=(W*3+3)&~3,i,j;HGDIOBJ ob=SelectObject(dc,b),of=SelectObject(dc,ft);
 for(j=0;j<H;j++)for(i=0;i<W;i++){p[j*st+i*3]=GetBValue(base);p[j*st+i*3+1]=GetGValue(base);p[j*st+i*3+2]=GetRValue(base);}
 SetTextColor(dc,fg);SetBkColor(dc,bg);SetBkMode(dc,mode);TextOutA(dc,x,y,s,n);GdiFlush();
 {char t[200];sprintf(t,"%s W=%d H=%d x=%d y=%d fg=%06x bg=%06x mode=%d base=%06x",tag,W,H,x,y,(unsigned)fg,(unsigned)bg,mode,(unsigned)base);rec(t,p,st*H);}
 SelectObject(dc,ob);SelectObject(dc,of);DeleteObject(b);DeleteDC(dc);}
static void ggo(const char*tag,HFONT ft,unsigned c,unsigned fmt){HDC dc=CreateCompatibleDC(0);HGDIOBJ of=SelectObject(dc,ft);GLYPHMETRICS gm;MAT2 m={{0,1},{0,0},{0,0},{0,1}};static unsigned char buf[1<<20];
 DWORD n=GetGlyphOutlineA(dc,c,fmt,&gm,sizeof buf,buf,&m);char t[200];if(n==GDI_ERROR)n=0;sprintf(t,"%s fmt=%u bb=%u,%u org=%ld,%ld inc=%d,%d",tag,fmt,gm.gmBlackBoxX,gm.gmBlackBoxY,gm.gmptGlyphOrigin.x,gm.gmptGlyphOrigin.y,gm.gmCellIncX,gm.gmCellIncY);rec(t,buf,n);SelectObject(dc,of);DeleteDC(dc);}
int main(void){int i,k,n=(int)strlen(G)/2;char t[128];f=fopen("out.bin","wb");
 {UINT v[4]={0};SystemParametersInfoA(0x4a,0,&v[0],0);SystemParametersInfoA(0x200a,0,&v[1],0);SystemParametersInfoA(0x200c,0,&v[2],0);SystemParametersInfoA(0x2012,0,&v[3],0);rec("spi",v,16);
  printf("spi %u %u %u %u\n",v[0],v[1],v[2],v[3]);}
 static const int hs[]={60,24,32,40,41,48,50,64,65,72,80,100,128,200};
 for(k=0;k<14;k++){int h=hs[k];int m=k==0?n:12,wt,q;
  for(wt=400;wt<=700;wt+=300){static const int qs[]={0,3,4,5,6};
   for(q=0;q<(k==0?5:3);q++){HFONT ft=mk(h,h/2,wt,qs[q]);for(i=0;i<m;i++){const unsigned char*c=(const unsigned char*)G+2*i;sprintf(t,"draw h=%d w=%d wt=%d q=%d c=%02x%02x",h,h/2,wt,qs[q],c[0],c[1]);draw(t,ft,(const char*)c,2,h+32,h+8,16,4,0xffffff,0,2,0);
     if(qs[q]==0||qs[q]==3){static const unsigned fm[]={1,2,6};int z;for(z=0;z<3;z++){sprintf(t,"ggo h=%d w=%d wt=%d q=%d c=%02x%02x",h,h/2,wt,qs[q],c[0],c[1]);ggo(t,ft,c[0]<<8|c[1],fm[z]);}}}
    DeleteObject(ft);}}}
 {HFONT a=mk(60,0,700,0),b=mk(60,30,700,0),r=mk(60,30,400,0);const char*c="\x8d\xce";static const COLORREF col[][3]={{0xffffff,0,0},{0,0xffffff,0xffffff},{0x808080,0,0},{0,0x808080,0x808080},{0xffffff,0x808080,0x808080},{0x808080,0xffffff,0xffffff},{0x0000ff,0xff0000,0xff0000},{0x204060,0xc0a080,0xc0a080},{0x404040,0,0},{0xc0c0c0,0,0},{0x404040,0xffffff,0xffffff},{0xc0c0c0,0xffffff,0xffffff},{0x102030,0x302010,0}, {0xffffff,0,0x3070b0}};
  draw("w0",a,c,2,92,68,16,4,0xffffff,0,2,0);draw("game",b,c,2,128,128,0,0,0xffffff,0,2,0);draw("game1",b,c,2,128,128,1,0,0xffffff,0,2,0);
  for(i=0;i<14;i++)for(k=1;k<3;k++){sprintf(t,"color%d",i);draw(t,b,c,2,92,68,16,4,col[i][0],col[i][1],k,col[i][2]);}
  for(i=0;i<256;i+=5){draw("rampfg",b,c,2,92,68,16,4,RGB(i,i,i),0,2,0);draw("rampbg",b,c,2,92,68,16,4,0xffffff,RGB(i,i,i),2,0);}
  draw("two",b,"\x8d\xce\x96\xa2",4,160,68,16,4,0xffffff,0,2,0);
  draw("ascii",b,"AgW1",4,160,68,16,4,0xffffff,0,2,0);}
 fclose(f);return 0;}
