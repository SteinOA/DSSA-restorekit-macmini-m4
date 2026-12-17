/* Pure fixtures: no libusb linkage, USB I/O, drivers, environment or machine IDs. */
#include <stdio.h>
#include "../src/restore_identity.h"
#define CHECK(test) do { if (!(test)) { fprintf(stderr,"FAIL line %d: %s\n",__LINE__,#test); return 1; } } while (0)
#define CPID UINT32_C(0x8132)
#define A UINT64_C(0x0123456789abcdef)
#define B UINT64_C(0xfedcba9876543210)
static size_t descriptor(const char *text, size_t units, unsigned char *out)
{
    size_t n = strlen(text);
    if (units < n || units > 126) return 0;
    memset(out,0,2 + units*2);
    out[0]=(unsigned char)(2 + units*2); out[1]=3;
    for(size_t i=0;i<n;i++) out[2+i*2]=(unsigned char)text[i];
    return 2+units*2;
}
int main(void)
{
    const char *plain[]={"000081320123456789ABCDEF","00008132FEDCBA9876543210"};
    const char *dashed[]={"00008132-0123456789ABCDEF","00008132-FEDCBA9876543210"};
    const char *lower[]={"00008132-0123456789abcdef","00008132-fedcba9876543210"};
    const uint64_t ids[]={A,B};
    unsigned char data[256]; char serial[128]; size_t count;
    for(size_t t=0;t<2;t++) {
        const char *forms[]={plain[t],dashed[t],lower[t]};
        for(size_t f=0;f<3;f++) {
            size_t n=strlen(forms[f]);
            for(size_t units=n;units<=40;units++) {
                count=descriptor(forms[f],units,data);
                CHECK(!rk_verify_restore_response(1,data,count,serial,sizeof(serial),CPID,ids[t]));
                CHECK(!strcmp(serial,forms[f]));
                CHECK(!strcmp(rk_verify_restore_response(1,data,count,serial,sizeof(serial),CPID,ids[1-t]),"authorized-identity-mismatch"));
                CHECK(!rk_authorized_restore_serial(forms[f],CPID+1,ids[t]));
                CHECK(!rk_authorized_restore_serial(forms[f],0,ids[t]));
                CHECK(!rk_authorized_restore_serial(forms[f],CPID,0));
                unsigned char guarded[132];
                for(size_t cap=0;cap<=n+2;cap++) {
                    memset(guarded,0xa5,sizeof(guarded));
                    const char *e=rk_verify_restore_response(1,data,count,(char*)guarded+1,cap,CPID,ids[t]);
                    CHECK((e==NULL)==(cap>n));
                    CHECK(guarded[0]==0xa5 && guarded[1+cap]==0xa5);
                    if(e && cap) CHECK(guarded[1]==0);
                }
            }
        }
        /* Change one identity digit while retaining valid UTF-16 and padding. */
        count=descriptor(dashed[t],40,data);
        data[2+24*2]=(data[2+24*2]=='0')?'1':'0';
        CHECK(!strcmp(rk_verify_restore_response(1,data,count,serial,sizeof(serial),CPID,ids[t]),"authorized-identity-mismatch"));
        count=descriptor(dashed[t],40,data);data[2+26*2]='A';
        CHECK(!strcmp(rk_verify_restore_response(1,data,count,serial,sizeof(serial),CPID,ids[t]),"nonzero-after-serial-padding"));
        CHECK(serial[0]==0);
        count=descriptor(dashed[t],40,data);data[3+25*2]=1;
        CHECK(!strcmp(rk_verify_restore_response(1,data,count,serial,sizeof(serial),CPID,ids[t]),"non-ascii-serial"));
        CHECK(serial[0]==0);
    }
    const char *bad[]={"", "00008132--0123456789ABCDEF", "00008132_0123456789ABCDEF", "00008132-0123456789ABCDEF ", "00008132-0123456789ABCDEG", "+0008132-0123456789ABCDEF", "0000813-20123456789ABCDEF", " 0008132-0123456789ABCDEF", "00008132-0123456789ABCDE", "00008132-0123456789ABCDEF0"};
    for(size_t i=0;i<sizeof(bad)/sizeof(bad[0]);i++) CHECK(!rk_authorized_restore_serial(bad[i],CPID,A));
    CHECK(!rk_authorized_restore_serial(NULL,CPID,A));
    /* The parser accepts all32CPID bits; supported-model policy stays above it. */
    CHECK(rk_authorized_restore_serial("89ABCDEF-0123456789ABCDEF",UINT32_C(0x89abcdef),A));
    CHECK(!rk_authorized_restore_serial("89ABCDEF-0123456789ABCDEF",CPID,A));
    CHECK(rk_authorized_restore_serial("00008132-FFFFFFFFFFFFFFFF",CPID,UINT64_MAX));
    CHECK(!strcmp(rk_verify_restore_response(1,NULL,0,serial,sizeof(serial),0,A),"missing-expected-identity"));
    CHECK(serial[0]==0);
    CHECK(!strcmp(rk_verify_restore_response(0,NULL,0,serial,sizeof(serial),CPID,A),"usb-transfer-not-completed"));
    CHECK(rk_verify_restore_response(1,NULL,0,serial,sizeof(serial),CPID,A)!=NULL);
    CHECK(rk_verify_restore_response(1,NULL,256,serial,sizeof(serial),CPID,A)!=NULL);
    CHECK(rk_verify_restore_response(1,NULL,0,NULL,0,CPID,A)!=NULL);
    count=descriptor(dashed[0],25,data);data[0]-=2;
    CHECK(rk_verify_restore_response(1,data,count,serial,sizeof(serial),CPID,A)!=NULL);
    count=descriptor(dashed[0],25,data);data[1]=2;
    CHECK(rk_verify_restore_response(1,data,count,serial,sizeof(serial),CPID,A)!=NULL);
    count=descriptor(dashed[0],25,data);data[3]=1;
    CHECK(rk_verify_restore_response(1,data,count,serial,sizeof(serial),CPID,A)!=NULL);
    count=descriptor(dashed[0],25,data);data[2]=0x80;
    CHECK(rk_verify_restore_response(1,data,count,serial,sizeof(serial),CPID,A)!=NULL);
    CHECK(rk_verify_restore_response(1,data,count-1,serial,sizeof(serial),CPID,A)!=NULL);
    uint16_t language=0;
    unsigned char english[]={4,3,9,4}, norwegian[]={4,3,0x14,4};
    unsigned char multiple[]={6,3,0x14,4,9,4}, zero[]={4,3,0,0};
    CHECK(!rk_advertised_language(english,sizeof(english),&language)&&language==0x0409);
    CHECK(!rk_advertised_language(norwegian,sizeof(norwegian),&language)&&language==0x0414);
    CHECK(!rk_advertised_language(multiple,sizeof(multiple),&language)&&language==0x0409);
    CHECK(rk_advertised_language(zero,sizeof(zero),&language)!=NULL);
    CHECK(rk_advertised_language(english,3,&language)!=NULL);
    CHECK(rk_advertised_language(english,2,&language)!=NULL);
    CHECK(rk_advertised_language(english,sizeof(english),NULL)!=NULL);
    puts("dynamic restore identity fixtures passed: two synthetic targets, no USB access");
    return 0;
}

