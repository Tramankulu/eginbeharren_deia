// rasterizador con sombreado de comic y tinta
#include <math.h>
#include <stdlib.h>
#include <string.h>
typedef unsigned char u8;
void ras(int nt,const float*P,const float*N,const float*UV,const float*ID,const int*F,int W,int H,const u8*tex,int tw,int th,u8*out,const float*sun,const float*cam){
 float*z=malloc(W*H*4),*idb=calloc(W*H,4);for(int i=0;i<W*H;i++)z[i]=1e9;
 for(int t=0;t<nt;t++){const int*f=F+3*t;const float*a=P+3*f[0],*b=P+3*f[1],*c=P+3*f[2];
  if(a[2]<.02||b[2]<.02||c[2]<.02)continue;
  float A=(b[0]-a[0])*(c[1]-a[1])-(b[1]-a[1])*(c[0]-a[0]);if(fabsf(A)<1e-6)continue;
  int x0=fmaxf(0,floorf(fminf(a[0],fminf(b[0],c[0])))),x1=fminf(W-1,ceilf(fmaxf(a[0],fmaxf(b[0],c[0]))));
  int y0=fmaxf(0,floorf(fminf(a[1],fminf(b[1],c[1])))),y1=fminf(H-1,ceilf(fmaxf(a[1],fmaxf(b[1],c[1]))));
  for(int y=y0;y<=y1;y++)for(int x=x0;x<=x1;x++){float w1=((x-a[0])*(c[1]-a[1])-(y-a[1])*(c[0]-a[0]))/A,w2=((b[0]-a[0])*(y-a[1])-(b[1]-a[1])*(x-a[0]))/A,w0=1-w1-w2;
   if(w0<0||w1<0||w2<0)continue;float iz=w0/a[2]+w1/b[2]+w2/c[2];float d=1/iz;if(d>=z[y*W+x])continue;z[y*W+x]=d;
   w0=w0/a[2]*d;w1=w1/b[2]*d;w2=w2/c[2]*d;
   #define I(q,k,s) (w0*q[s*f[0]+k]+w1*q[s*f[1]+k]+w2*q[s*f[2]+k])
   float n[3]={I(N,0,3),I(N,1,3),I(N,2,3)};float l=sqrtf(n[0]*n[0]+n[1]*n[1]+n[2]*n[2])+1e-9;for(int k=0;k<3;k++)n[k]/=l;
   float u=I(UV,0,2),v=I(UV,1,2);idb[y*W+x]=I(ID,0,1);
   const u8*T=tex+3*(((int)(v*th))*tw+(int)(u*tw));
   float nd=n[0]*sun[0]+n[1]*sun[1]+n[2]*sun[2];
   #define S(e0,e1,x) ({float t_=((x)-(e0))/((e1)-(e0));t_=t_<0?0:t_>1?1:t_;t_*t_*(3-2*t_);})
   float band=S(.02,.14,nd)*(.8+.2*S(.35,.5,nd));
   {float q=v>.5?.30:.65;band=band*(1-q)+q*S(-.35,.60,nd);}
   float sh[3]={.67*1.38*(v>.5?.82:.92),.56*1.38*(v>.5?.86:.95),.53*1.38*.95},su[3]={.98,1.12,1.23};
   // vista: cam[0..2] = direccion media hacia el ojo
   float h[3]={sun[0]+cam[0],sun[1]+cam[1],sun[2]+cam[2]};l=sqrtf(h[0]*h[0]+h[1]*h[1]+h[2]*h[2]);
   float nh=(n[0]*h[0]+n[1]*h[1]+n[2]*h[2])/l;
   float br=v<.09375?1:v<.2?.25:0; if(v*2048>13*48&&v*2048<14*48)br=.1;
   float sky=S(.70,1.,n[1])*br*.24*(.4+.6*band);
   float sp=S(.88,.98,nh)*br*.36*band;
   for(int k=0;k<3;k++){float c=T[k]/255.f*(sh[k]*(1-band)+su[k]*band);c+=sky*(k==0?.42:k==1?.38:.36)+sp*(k==0?.75:k==1?.85:.9)*.6;c=c<0?0:c>1?1:c;out[3*(y*W+x)+k]=c*255;}
  }}
 // tinta
 u8*o=malloc(W*H*3);memcpy(o,out,W*H*3);
 for(int y=1;y<H-1;y++)for(int x=1;x<W-1;x++){int i=y*W+x;float a=idb[i+W+1]-idb[i-W-1],b=idb[i-W+1]-idb[i+W-1];float e=S(.025,.16,fabsf(a)+fabsf(b))*.88;
  float q[3]={.24,.24,.30};for(int k=0;k<3;k++)out[3*i+k]=o[3*i+k]*(1-e*(1-q[k]));}
 free(z);free(idb);free(o);}
