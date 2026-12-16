// UDP link emulator: link LPORT DPORT delay_ms(one way) rate_mbit buffer_kb loss%(data dir)
#define _GNU_SOURCE
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <unistd.h>
#include <time.h>
#include <poll.h>
#include <signal.h>
#include <sys/socket.h>
#include <netinet/in.h>
#include <arpa/inet.h>
typedef struct{double t;int n;char d[1600];}P;
#define N 131072
static P *q[2];static unsigned h[2],t[2];
static double now(){struct timespec s;clock_gettime(CLOCK_MONOTONIC,&s);return s.tv_sec+s.tv_nsec/1e9;}
static long in,drop,lossd,bytes;
static void fin(int x){fprintf(stderr,"pkts=%ld bytes=%ld taildrop=%.2f%% random=%.2f%%\n",in,bytes,100.0*drop/(in?in:1),100.0*lossd/(in?in:1));_exit(0);}
int main(int c,char**v){int lp=atoi(v[1]),dp=atoi(v[2]);double dl=atof(v[3])/1e3,rate=atof(v[4])*1e6/8,buf=atof(v[5])*1024,loss=atof(v[6])/100;
 signal(SIGTERM,fin);signal(SIGINT,fin);srand48(7);
 q[0]=malloc(sizeof(P)*N);q[1]=malloc(sizeof(P)*N);
 int a=socket(AF_INET,SOCK_DGRAM,0),b=socket(AF_INET,SOCK_DGRAM,0);int sz=4<<20;setsockopt(a,SOL_SOCKET,SO_RCVBUF,&sz,4);setsockopt(b,SOL_SOCKET,SO_RCVBUF,&sz,4);
 struct sockaddr_in L={.sin_family=AF_INET,.sin_port=htons(lp)},D={.sin_family=AF_INET,.sin_port=htons(dp)},C={0};inet_aton("127.0.0.1",&L.sin_addr);inet_aton("127.0.0.1",&D.sin_addr);
 bind(a,(void*)&L,sizeof L);connect(b,(void*)&D,sizeof D);double fr=0;
 struct pollfd f[2]={{a,POLLIN},{b,POLLIN}};
 for(;;){double n=now();int any=0;
  for(int i=0;i<2;i++)while(h[i]!=t[i]&&q[i][h[i]%N].t<=n){P*p=&q[i][h[i]%N];if(i==0)send(b,p->d,p->n,0);else sendto(a,p->d,p->n,0,(void*)&C,sizeof C);h[i]++;any=1;}
  for(int k=0;k<64;k++){P*p=&q[0][t[0]%N];socklen_t l=sizeof C;int r=recvfrom(a,p->d,1600,MSG_DONTWAIT,(void*)&C,&l);if(r<=0)break;any=1;n=now();in++;bytes+=r;
   if(fr<n)fr=n;if((fr-n)*rate>buf||t[0]-h[0]>=N-1){drop++;continue;}fr+=(r+28)/rate;if(drand48()<loss){lossd++;continue;}p->n=r;p->t=fr+dl;t[0]++;}
  for(int k=0;k<64;k++){P*p=&q[1][t[1]%N];int r=recv(b,p->d,1600,MSG_DONTWAIT);if(r<=0)break;any=1;if(t[1]-h[1]>=N-1)continue;p->n=r;p->t=now()+dl;t[1]++;}
  if(!any){struct timespec w={0,50000};ppoll(f,2,&w,0);}
 }}
