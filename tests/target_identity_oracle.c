/* Independent pure-data oracle and deterministic mutation corpus.
 * Deliberately compares fixed synthetic string literals, not numeric parsing
 * or any production helper. No libusb, Windows, environment, or hardware API.
 */
#include <stdio.h>
#include <stdlib.h>
#include <inttypes.h>
#include <ctype.h>
#include "../engine/crates/restorekit-sys/vendor/usbmuxd/src/restore_identity.h"
#define CHECK(t) do {if(!(t)){fprintf(stderr,"oracle FAIL line %d iteration %u: %s\n",__LINE__,iteration,#t);return 1;}}while(0)
static uint32_t seed=UINT32_C(0x726b1234);
static uint32_t next_value(void){seed=seed*UINT32_C(1664525)+UINT32_C(1013904223);return seed;}
static const uint64_t ids[]={UINT64_C(0x0123456789abcdef),UINT64_C(0xfedcba9876543210)};
static const char *flat[]={"000081320123456789ABCDEF","00008132FEDCBA9876543210"};
static size_t sample(unsigned char *out, unsigned target, unsigned dashed, unsigned padding)
{
    size_t p=0;
    memset(out,0,256);
    for(size_t i=0;i<24;i++){
        if(dashed&&i==8)out[2+2*p++]='-';
        out[2+2*p++]=(unsigned char)flat[target][i];
    }
    p+=padding;out[0]=(unsigned char)(2+p*2);out[1]=3;return 2+p*2;
}
static int oracle(int completed,const unsigned char *data,size_t size,size_t capacity,uint32_t cpid,uint64_t ecid)
{
    if(!completed||!cpid||!ecid||!data||size<2||size>255||(size%2)||data[1]!=3||data[0]!=size)return 0;
    size_t n=(size-2)/2;
    /* Strip complete zero code units from the end only. */
    while(n&&data[2+(n-1)*2]==0&&data[3+(n-1)*2]==0)n--;
    if((n!=24&&n!=25)||capacity<=n)return 0;
    char compact[25];size_t o=0;
    for(size_t i=0;i<n;i++){
        unsigned char lo=data[2+i*2],hi=data[3+i*2];
        if(hi||!lo||lo>127)return 0;
        if(n==25&&i==8){if(lo!='-')return 0;continue;}
        if(!((lo>='0'&&lo<='9')||(lo>='a'&&lo<='f')||(lo>='A'&&lo<='F')))return 0;
        compact[o++]=(char)((lo>='a'&&lo<='f')?lo-32:lo);
    }
    compact[o]=0;
    if(cpid!=UINT32_C(0x8132))return 0;
    if(ecid==ids[0])return strcmp(compact,flat[0])==0;
    if(ecid==ids[1])return strcmp(compact,flat[1])==0;
    return 0;
}
int main(void)
{
    unsigned char data[256],guard[132];unsigned accepted=0,rejected=0;
    { const unsigned char languages[]={6,3,0x14,4,9,4}; uint16_t selected=0;
      if(rk_advertised_language(languages,sizeof(languages),&selected)||selected!=0x0409){fprintf(stderr,"language sanity failed\n");return 1;} }
    for(unsigned iteration=0;iteration<60000;iteration++){
        unsigned target=(iteration>>1)%2,dashed=iteration%2;
        size_t size=sample(data,target,dashed,next_value()%17);
        unsigned mutation=iteration%8;
        if(mutation==1){unsigned offset=next_value()%(unsigned)size;data[offset]^=(unsigned char)(1+(next_value()%255));}
        if(mutation==2)size=next_value()%256;
        if(mutation==3){for(size_t n=0;n<size;n++)data[n]=(unsigned char)next_value();}
        if(mutation==4){for(size_t n=2;n<size;n+=2)if(data[n]>='A'&&data[n]<='F')data[n]=(unsigned char)(data[n]+32);}
        if(mutation==5){data[2+26*2]='A';if(size<56){size=56;data[0]=56;}}
        uint32_t cpid=(iteration%31==0)?0:UINT32_C(0x8132);
        uint64_t expected=(iteration%19==0)?0:ids[(iteration/3)%2];
        size_t capacity=(iteration%5==0)?(next_value()%31):128;
        int completed=iteration%13!=0;
        memset(guard,0xa5,sizeof(guard));
        int actual=rk_verify_restore_response(completed,data,size,(char*)guard+1,capacity,cpid,expected)==NULL;
        int wanted=oracle(completed,data,size,capacity,cpid,expected);
        CHECK(actual==wanted);
        CHECK(guard[0]==0xa5 && guard[1+capacity]==0xa5);
        if(actual){accepted++;CHECK(memchr(guard+1,0,capacity)!=NULL);}else rejected++;
    }
    /* Ensure the corpus exercises positive decisions, not only rejection. */
    if(accepted<3000||rejected<30000){fprintf(stderr,"Insufficient oracle coverage: %u/%u\n",accepted,rejected);return 1;}
    printf("independent synthetic identity oracle passed: accepted=%u rejected=%u cases=60000\n",accepted,rejected);
    return 0;
}

