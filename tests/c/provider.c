#include <quartz_gl.h>
#include <stdio.h>
#include <string.h>
extern void glTexImage2D(unsigned,int,int,int,int,int,unsigned,unsigned,const void*);
extern void glBindTexture(unsigned,unsigned),glTexParameteri(unsigned,unsigned,int);
extern void glReadPixels(int,int,int,int,unsigned,unsigned,void*);
extern const char *glGetString(unsigned);
extern void glGetIntegerv(unsigned,int*);
#define GL(fn) ((__typeof__(&fn))quartz_gl_proc(#fn))
static unsigned compile(unsigned type,const char *defines,const char *source){
    const char *parts[]={"#version 140\n#define GLSL140\n",defines,source};
    unsigned id=GL(glCreateShader)(type);
    GL(glShaderSource)(id,3,parts,0);
    GL(glCompileShader)(id);
    int ok=0;
    GL(glGetShaderiv)(id,0x8b81,&ok);
    if(!ok){
        char log[256];
        GL(glGetShaderInfoLog)(id,sizeof log,0,log);
        puts(log);
        GL(glDeleteShader)(id);
        return 0;
    }
    return id;
}
static unsigned program(unsigned v,unsigned f){
    if(!v||!f)return 0;
    unsigned p=GL(glCreateProgram)();
    GL(glAttachShader)(p,v);
    GL(glAttachShader)(p,f);
    GL(glBindFragDataLocation)(p,0,"c");
    GL(glLinkProgram)(p);
    GL(glDeleteShader)(v);
    GL(glDeleteShader)(f);
    int ok=0;
    GL(glGetProgramiv)(p,0x8b82,&ok);
    if(!ok){
        char log[256];
        GL(glGetProgramInfoLog)(p,sizeof log,0,log);
        puts(log);
        return 0;
    }
    return p;
}
int main(void){
    char fmt[64];
    snprintf(fmt,sizeof fmt,"%*.*jd/%*s/%#06jx",-6,3,(long)-7,-2,"x",(unsigned long)15);
    if(strcmp(fmt,"-007  /x /0x000f"))return 18;
    if(quartz_gl_open(640,480))return 1;
    if(quartz_gl_proc("glUseProgram"))return 9;
    if(quartz_gl_provider())return 2;
    if(quartz_gl_proc("glUnsupported"))return 3;
    if(compile(0x8b30,"","#error expected_failure\n"))return 4;
#ifdef DP_VERTEX
    for(unsigned i=0;i<sizeof dp_core/sizeof *dp_core;i++)
        if(!quartz_gl_proc(dp_core[i])){puts(dp_core[i]);return 11;}
    printf("%u core entry points\n",(unsigned)(sizeof dp_core/sizeof *dp_core));
#define PAIR(k) {k##_VERTEX,k##_FRAGMENT}
    const char *variants[][2]={PAIR(DP),PAIR(ALPHA),PAIR(RGB),PAIR(MOD),PAIR(GLOW),PAIR(MIX),
        PAIR(FLAT),PAIR(LIGHTMAP),PAIR(VERTEXCOLOR),PAIR(DEPTH),PAIR(POST),PAIR(TINT),PAIR(BLOOM)};
    for(unsigned i=0;i<sizeof variants/sizeof variants[0];i++){
        unsigned dp=program(compile(0x8b31,variants[i][0],dp_source),compile(0x8b30,variants[i][1],dp_source));
        if(!dp){printf("failed variant %u\n",i);return 5;}
        GL(glDeleteProgram)(dp);
    }
    puts("host linked 13 DarkPlaces variants");
#endif
    unsigned p=program(compile(0x8b31,"","void main(){vec2 a[3]=vec2[3](vec2(-1,-1),vec2(3,-1),vec2(-1,3));gl_Position=vec4(a[gl_VertexID],0,1);}"),
        compile(0x8b30,"","uniform sampler2D tex;out vec4 c;void main(){float x=0.;for(int i=0;i<4;i++)x+=.25;c=texture(tex,vec2(.5))*x;}"));
    if(!p)return 6;
    puts(GL(glGetString)(0x1f02));
    int viewport[4]={0};
    GL(glGetIntegerv)(0xba2,viewport);
    if(viewport[2]!=640 || viewport[3]!=480)return 12;
    unsigned vao,pixel=0;
    GL(glGenVertexArrays)(1,&vao);
    GL(glBindVertexArray)(vao);
    GL(glUseProgram)(p);
    unsigned fb;
    GL(glGenFramebuffers)(1,&fb);
    GL(glBindFramebuffer)(0x8d40,fb);
    if(GL(glCheckFramebufferStatus)(0x8d40)!=0x8cd7)return 10;
    GL(glBindFramebuffer)(0x8d40,0);
    GL(glDeleteFramebuffers)(1,&fb);
    unsigned tex,data[2048];
    for(unsigned i=0;i<2048;i++)data[i]=0xff00ff00;
    GL(glGenTextures)(1,&tex);
    GL(glActiveTexture)(0x84c3);
    GL(glBindTexture)(0xde1,tex);
    GL(glTexParameteri)(0xde1,0x2801,0x2600);
    GL(glTexImage2D)(0xde1,0,0x1908,64,32,0,0x1908,0x1401,data);
    int loc=GL(glGetUniformLocation)(p,"tex"),value=0,len=0,size=0;
    unsigned type=0;
    GL(glGetActiveUniform)(p,0,sizeof fmt,&len,&size,&type,fmt);
    if(len!=3||strcmp(fmt,"tex")||size!=1||type!=0x8b5e)return 19;
    GL(glUniform1i)(loc,3);
    GL(glGetUniformiv)(p,loc,&value);
    if(value!=3)return 20;
    GL(glDrawArrays)(4,0,3);
    GL(glReadPixels)(320,240,1,1,0x1908,0x1401,&pixel);
    printf("provider pixel %x\n",pixel);
    if(pixel!=0xff00ff00||GL(glGetError)())return 7;
    data[2047]=0;
    GL(glGetTexImage)(0xde1,0,0x1908,0x1401,data);
    if(data[2047]!=pixel)return 13;
    unsigned indexed=program(compile(0x8b31,"","in vec2 pos; uniform mat2 m; void main(){gl_Position=vec4(m*pos,0,1);}"),
        compile(0x8b30,"","uniform vec4 tint;out vec4 c;void main(){c=tint;}"));
    if(!indexed)return 14;
    GL(glUseProgram)(indexed);
    unsigned buffers[2],slot=GL(glGetAttribLocation)(indexed,"pos");
    GL(glGenBuffers)(2,buffers);
    GL(glBindBuffer)(0x8892,buffers[0]);
    float vertices[]={-1,-1,3,-1,-1,3},ident[]={1,0,0,1},red[]={1,0,0,1};
    GL(glBufferData)(0x8892,sizeof vertices,vertices,0x88e4);
    GL(glVertexAttribPointer)(slot,2,0x1406,0,0,0);
    GL(glEnableVertexAttribArray)(slot);
    GL(glBindBuffer)(0x8893,buffers[1]);
    GL(glBufferData)(0x8893,6,0,0x88e4);
    unsigned short *indices=GL(glMapBuffer)(0x8893,0x88b9);
    if(!indices)return 15;
    for(int i=0;i<3;i++)indices[i]=i;
    if(!GL(glUnmapBuffer)(0x8893))return 16;
    GL(glUniformMatrix2fv)(GL(glGetUniformLocation)(indexed,"m"),1,0,ident);
    GL(glUniform4fv)(GL(glGetUniformLocation)(indexed,"tint"),1,red);
    GL(glDrawElements)(4,3,0x1403,0);
    GL(glReadPixels)(320,240,1,1,0x1908,0x1401,&pixel);
    if(pixel!=0xff0000ff||GL(glGetError)())return 17;
    puts("mapped indexed draw and uniforms OK");
    GL(glDeleteBuffers)(2,buffers);
    GL(glDeleteProgram)(indexed);
    if(quartz_gl_present())return 8;
    GL(glDeleteTextures)(1,&tex);
    GL(glUseProgram)(0);
    GL(glDeleteProgram)(p);
    GL(glDeleteVertexArrays)(1,&vao);
    quartz_gl_close();
    puts("host shader draw OK");
    return 0;
}
