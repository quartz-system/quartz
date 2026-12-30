// Exercise the public C interface, including rows wider than one display message.
#include <quartz_gl.h>
#include <stdio.h>
extern void glClearColor(float,float,float,float), glClearDepth(double);
extern void glClear(unsigned), glClearStencil(int), glEnable(unsigned);
extern void glReadPixels(int,int,int,int,unsigned,unsigned,void*);
extern void glBindTexture(unsigned,unsigned), glTexParameteri(unsigned,unsigned,int);
extern void glTexImage2D(unsigned,int,int,int,int,int,unsigned,unsigned,const void*);
extern void glBegin(unsigned), glEnd(void), glTexCoord2f(float,float), glVertex2f(float,float);
extern unsigned glGetError(void);
extern const char *glGetString(unsigned);

extern void glDisable(unsigned),glGetIntegerv(unsigned,int*),glTranslatef(float,float,float),glLoadIdentity(void);
extern void glClipPlane(unsigned,const double*),glGetClipPlane(unsigned,double*);
extern unsigned char glIsEnabled(unsigned);
extern void glVertexPointer(int,unsigned,int,const void*),glEnableClientState(unsigned),glDisableClientState(unsigned);
extern void glDrawElements(unsigned,int,unsigned,const void*);
extern void glDrawArrays(unsigned,int,int),glShadeModel(unsigned),glColor3f(float,float,float);
static unsigned pixel(int x,int y) {
    unsigned p=0;
    glReadPixels(x,y,1,1,0x1908,0x1401,&p);
    return p&0xffffff;
}
static int clip_test(void) {
    const double x[]={1,0,0,0}, y[]={0,-1,0,0};
    double eq[4];
    int limit=0;
    glGetIntegerv(0xd32,&limit);
    if(limit!=6) return 10;
    glTranslatef(.25,0,0);
    glClipPlane(0x3000,x);
    glLoadIdentity();
    glGetClipPlane(0x3000,eq);
    if(eq[0]!=1 || eq[3]!=-.25) return 11;
    glClipPlane(0x3005,y);
    glEnable(0x3000);
    glEnable(0x3005);
    if(!glIsEnabled(0x3005)) return 12;
    glClearColor(0,0,0,1);
    glClear(0x4000);
    const float quad[]={-1,-1,1,-1,-1,1,1,1};
    glVertexPointer(2,0x1406,0,quad);
    glEnableClientState(0x8074);
    glDrawArrays(8,0,4);

    if(pixel(900,100)!=0xffffff || pixel(799,100) || pixel(900,400) || glGetError()) return 13;
    glClear(0x4000);
    const unsigned char indices[]={0,1,2,2,1,3};
    glDrawElements(4,6,0x1401,indices);
    glDisableClientState(0x8074);
    if(pixel(801,200)!=0xffffff || pixel(799,200) || pixel(900,401) || glGetError()) return 24;
    glDisable(0x3005);
    glClear(0x4000);
    glBegin(3);
    glColor3f(1,0,0);glVertex2f(-1,.5015);
    glColor3f(0,0,1);glVertex2f(1,.5015);
    glEnd();
    unsigned middle=pixel(960,540);
    unsigned blue=middle>>16, red=middle&255;
    if(pixel(600,540) || red<60 || red>68 || blue<187 || blue>195 || glGetError()) return 25;
    puts("indexed clipping and line color interpolation OK");
    glShadeModel(0x1d00);
    glBegin(7);
    glColor3f(1,0,0); glVertex2f(-1,-1);glVertex2f(1,-1);glVertex2f(1,1);
    glColor3f(0,1,0); glVertex2f(-1,1);
    glEnd();
    if(pixel(900,100)!=0xff00 || pixel(900,650)!=0xff00 || pixel(799,100) || glGetError()) return 14;
    glDisable(0x3000);
    glShadeModel(0x1d01);
    glColor3f(1,1,1);
    glEnable(0x3006);
    if(glGetError()!=0x500) return 15;
    puts("eye planes, quad strip and flat shading OK");
    return 0;
}

extern void glColorMask(unsigned char,unsigned char,unsigned char,unsigned char);
extern void glScissor(int,int,int,int), glStencilMask(unsigned),glDepthMask(unsigned char);
extern void glTexEnvf(unsigned,unsigned,float),glActiveTextureARB(unsigned);
static int partial_clear(void){
    glClearColor(1,0,0,1);
    glClearStencil(0xa0);
    glClear(0x4400);
    glEnable(0xc11);
    glScissor(8,10,4,6);
    glColorMask(0,1,0,0);
    glClearColor(0,1,1,1);
    glStencilMask(15);
    glClearStencil(7);
    glClear(0x4400);
    unsigned char st[4]={0};
    glReadPixels(9,11,1,1,0x1901,0x1401,st);
    if(pixel(9,11)!=0xffff || pixel(9,16)!=255 || st[0]!=0xa7 || glGetError()) return 16;
    glDisable(0xc11);
    glColorMask(1,1,1,1);
    glStencilMask(255);
    puts("masked scissor clear OK");
    return 0;
}
extern void glPixelStorei(unsigned,int);
static int alignment(void) {
    unsigned char rgb[8]={0};
    int pack=0;
    glPixelStorei(0xd05,1);
    glPixelStorei(0xd05,3);
    if(glGetError()!=0x501)return 21;
    glGetIntegerv(0xd05,&pack);
    glReadPixels(0,0,1,2,0x80e0,0x1401,rgb);
    if(pack!=1 || rgb[2]!=255 || rgb[5]!=255 || rgb[6])return 22;
    glPixelStorei(0xd05,4);
    glEnable(0xde1);
    glBindTexture(0xde1,3);
    glTexParameteri(0xde1,0x2801,0x2600);
    glTexParameteri(0xde1,0x2800,0x2600);
    glPixelStorei(0xcf5,1);
    unsigned char blocks[16]={0,248,0,0,0,0,0,0,0,0,0,0,0,0,0,0};
    unsigned char saved[16];
    unsigned decoded[32];
    glCompressedTexImage2D(0xde1,0,0x83f0,7,4,0,16,blocks);
    glCompressedTexSubImage2D(0xde1,0,4,0,3,4,0x83f0,8,blocks);
    glGetCompressedTexImage(0xde1,0,saved);
    glGetTexImage(0xde1,0,0x1908,0x1401,decoded);
    if(saved[9]!=248 || decoded[27]!=0xff0000ff || glGetError())return 157;
    blocks[0]=0x55;blocks[8]=0xe0;blocks[9]=7;
    glCompressedTexImage2D(0xde1,0,0x83f2,4,4,0,16,blocks);
    glGetTexImage(0xde1,0,0x1908,0x1401,decoded);
    if(decoded[0]!=0x5500ff00)return 158;
    blocks[0]=129;
    glCompressedTexImage2D(0xde1,0,0x83f3,4,4,0,16,blocks);
    glGetTexImage(0xde1,0,0x1908,0x1401,decoded);
    if(decoded[0]!=0x8100ff00 || glGetError())return 159;
    puts("BC1 partial block, BC2 and BC3 alpha OK");
    const unsigned char bgr[8]={0,0,255,255,0,0};
    glTexImage2D(0xde1,0,0x1907,1,2,0,0x80e0,0x1401,bgr);
    int internal=0;
    unsigned texels[2]={0};
    glGetTexLevelParameteriv(0xde1,0,0x1003,&internal);
    glGetTexImage(0xde1,0,0x80e1,0x1401,texels);
    if(internal!=0x1907 || texels[0]!=0xffff0000 || texels[1]!=0xff0000ff) return 123;
    glGetTexImage(0xde1,0,0x1908,0x1401,texels);
    if(texels[0]!=0xff0000ff || texels[1]!=0xffff0000 || glGetError()) return 124;
    glGenerateMipmap(0xde1);
    glGetTexImage(0xde1,1,0x80e1,0x1401,texels);
    glGetTexParameteriv(0xde1,0x2800,&internal);
    if(texels[0]!=0xff800080 || internal!=0x2600 || glGetError()) return 127;
    glPixelStorei(0xcf5,4);
    glBegin(4);
    glTexCoord2f(.5,.75);glVertex2f(-1,-1);glVertex2f(3,-1);glVertex2f(-1,3);
    glEnd();
    if(pixel(100,100)!=0xff0000 || glGetError())return 23;
    puts("packed BGR upload and readback OK");
    return 0;
}
static int environments(void){
    glDisable(0xde1);
    glActiveTextureARB(0x84c1);
    glEnable(0xde1);
    glBindTexture(0xde1,2);
    unsigned red=0xff0000ff;
    glTexImage2D(0xde1,0,0x1908,1,1,0,0x1908,0x1401,&red);
    glColor3f(0,1,0);
    const int modes[]={0x1e01,0x104,0x2101,0x2100};
    const unsigned expected[]={255,0xffff,255,0};
    for(int i=0;i<4;++i){
        glTexEnvf(0x2300,0x2200,modes[i]);
        glBegin(4);
        glVertex2f(-1,-1);glVertex2f(3,-1);glVertex2f(-1,3);
        glEnd();
        if(pixel(100,100)!=expected[i] || glGetError())return 17+i;
    }
    puts("second texture unit and combine modes OK");
    return 0;
}

static int compile(unsigned shader,const char *source) {
    int ok=0;
    glShaderSource(shader,1,&source,0);
    glCompileShader(shader);
    glGetShaderiv(shader,0x8b81,&ok);
    return ok;
}

#ifdef DP_VERTEX
static int upstream(unsigned shader,const char *defines) {
    const char *parts[]={"#version 140\n","#define GLSL140\n",defines,dp_source};
    int ok=0;
    glShaderSource(shader,4,parts,0);
    glCompileShader(shader);
    glGetShaderiv(shader,0x8b81,&ok);
    if(!ok)printf("compile failed: %s\n",defines);
    return ok;
}
#endif

static int programmable(void) {
    unsigned vs=glCreateShader(0x8b31), fs=glCreateShader(0x8b30), p=glCreateProgram();
    int ok=0,n=0;
    char log[8];
    if(compile(fs,"out vec4 c; uniform bool enabled;"
                  "void main(){if(enabled)c=vec4(1.0);}"))return 186;
    if(compile(fs,"out vec4 c; void main(){c=vec4(1.0);"
                  "if(c.a<0.5)discard; c=vec4(0.0);}"))return 187;
    if(compile(fs,"#ifdef UNSET\nvoid main(){}\n"))return 249;
    if(compile(fs,"#define LOOP LOOP\nout vec4 c;void main(){c=LOOP;}"))return 250;
    if(!compile(fs,"#define SCALE(x) vec4(x)\n#define ON\n#if defined(ON) && !defined(OFF)\nout vec4 c;void main(){c=SCALE(0.5);}\n#else\n#error bad branch\n#endif\n"))return 251;
    if(compile(fs,"void main(){bad;}")) return 31;
    glGetShaderInfoLog(fs,sizeof log,&n,log);
    if(n<=0 || n>=sizeof log || log[n]) return 32;
    if(!compile(vs,"#version 150\nin vec4 position; in vec4 tint; uniform mat4 matrix;"
                   "out vec4 v; void main(){gl_Position=matrix*position; v=tint;}")) return 33;
    glAttachShader(p,vs);
    glAttachShader(p,fs);
    unsigned shaders[2];
    glGetAttachedShaders(p,2,&n,shaders);
    if(n!=2 || shaders[0]!=vs || shaders[1]!=fs) return 121;
    glGetShaderSource(vs,sizeof log,&n,log);
    if(n!=7 || log[0]!='#' || log[6]!='o' || log[7]) return 122;
    glDepthRangef(0,1);
    glBindAttribLocation(p,3,"position");
    glBindAttribLocation(p,1,"tint");
    if(!compile(fs,"in vec4 missing; out vec4 color; void main(){color=missing;}")) return 34;
    glLinkProgram(p);
    glGetProgramiv(p,0x8b82,&ok);
    if(ok) return 35;
    unsigned vao,b[2];
    float vertices[]={-1,-1,0,1, 1,0,1,1, 3,-1,0,1, 1,0,1,1, -1,3,0,1, 1,0,1,1};
    float matrix[]={1,0,0,0, 0,1,0,0, 0,0,1,0, 0,0,0,1};
    unsigned short idx[]={0,1,2};
    glGenVertexArrays(1,&vao);
    glBindVertexArray(vao);
    glGenBuffers(2,b);
    if(glIsBuffer(b[0])) return 128;
    glBindBuffer(0x8892,b[0]);
    if(!glIsBuffer(b[0])) return 129;
    glBufferData(0x8892,sizeof vertices,vertices,0x88e4);
    glBindBuffer(0x8893,b[1]);
    glBufferData(0x8893,sizeof idx,idx,0x88e4);
    glVertexAttribPointer(3,4,0x1406,0,32,0);
    glVertexAttribPointer(1,4,0x1406,0,32,(void*)16);
    glEnableVertexAttribArray(3);
    glEnableVertexAttribArray(1);
    void *offset=0;
    glGetVertexAttribPointerv(1,0x8645,&offset);
    if(offset!=(void*)16) return 130;
    if(!compile(vs,"in vec4 position; in vec3 tint; uniform mat3 transform; uniform vec4 scale;"
                   "out vec3 v; void main(){gl_Position=position*scale; v=transform*tint;}") ||
       !compile(fs,"in vec3 v; uniform vec4 scale; out vec4 color; void main(){color=vec4(v,1.0)*scale;}"))return 131;
    glLinkProgram(p);
    glValidateProgram(p);
    glGetProgramiv(p,0x8b83,&ok);
    if(!ok) return 132;
    glGetProgramiv(p,0x8b86,&n);
    if(n!=2) return 133;
    const char *names[]={"transform","scale","absent"};
    unsigned ids[3];
    int types[2];
    glGetUniformIndices(p,3,names,ids);
    glGetActiveUniformsiv(p,2,ids,0x8a37,types);
    if(types[0]!=0x8b5b || types[1]!=0x8b52 || ids[2]!=~0u) return 134;
    glUseProgram(p);
    int location=glGetUniformLocation(p,"transform");
    float values[9]={0};
    glUniformMatrix3fv(location,1,1,(float[]){0,0,0,1,0,0,0,0,0});
    glGetUniformfv(p,location,values);
    if(values[1]!=1 || values[3]!=0) return 135;
    glUniform4f(glGetUniformLocation(p,"scale"),1,1,1,1);
    glDrawArrays(4,0,3);
    glFlush();
    if(pixel(640,360)!=0xff00 || glGetError())return 136;
    puts("matrix, shared uniform and reflection OK");
    if(!compile(fs,"uniform ivec4 shade; out vec4 color; void main(){color=vec4(shade);}")) return 142;
    glLinkProgram(p);
    glUseProgram(p);
    int shade=glGetUniformLocation(p,"shade"), exact[4]={0};
    glUniform4i(shade,2147483647,-123456789,0,1);
    glGetUniformiv(p,shade,exact);
    if(exact[0]!=2147483647 || exact[1]!=-123456789) return 143;
    glUniform4iv(shade,1,(int[]){1,0,0,1});
    glUniform4f(glGetUniformLocation(p,"scale"),1,1,1,1);
    glDrawArrays(4,0,3);
    if(pixel(640,360)!=0xff || glGetError())return 144;
    puts("integer uniform conversion OK");
    if(!compile(vs,"in vec4 position; layout(std140) uniform Scene { mat4 projection; };"
                   "void main(){gl_Position=projection*position;}")) return 145;
    glLinkProgram(p);
    glUseProgram(p);
    unsigned ubo;
    char blockname[8]={0};
    if(glGetUniformBlockIndex(p,"Scene")!=0 || glGetUniformLocation(p,"projection")!=-1)return 146;
    glGetActiveUniformBlockName(p,0,8,&n,blockname);
    if(n!=5 || blockname[0]!='S')return 147;
    glUniformBlockBinding(p,0,3);
    glGetActiveUniformBlockiv(p,0,0x8a40,&n);
    if(n!=64)return 148;
    glGenBuffers(1,&ubo);
    glBindBufferBase(0x8a11,3,ubo);
    glBufferData(0x8a11,128,0,0x88e4);
    glBufferSubData(0x8a11,64,64,matrix);
    matrix[12]=5;
    glBufferSubData(0x8a11,0,64,matrix);
    matrix[12]=0;
    glUniform4i(glGetUniformLocation(p,"shade"),0,1,0,1);
    glDrawArrays(4,0,3);
    if(pixel(640,360)!=0xff || glGetError())return 149;
    glBindBufferRange(0x8a11,3,ubo,64,64);
    glGetIntegeri_v(0x8a29,3,&n);
    if(n!=64)return 150;
    glDrawArrays(4,0,3);
    if(pixel(640,360)!=0xff00 || glGetError())return 151;
    glDeleteBuffers(1,&ubo);
    glGetIntegeri_v(0x8a28,3,&n);
    if(n || glGetError())return 152;
    puts("std140 transform and indexed range OK");
    glUseProgram(0);
    if(!compile(vs,"in vec4 position; in vec4 tint; uniform mat4 matrix;"
                   "out vec4 v; void main(){gl_Position=matrix*position; v=tint;}")) return 137;
    if(!compile(fs,"in vec4 v; out vec4 color; uniform bool dim;"
                   "void main(){if(dim){color=v/2.0;}else{color=abs(vec4(-1,0,0,1));}}"))return 178;
    glLinkProgram(p);
    glUseProgram(p);
    glUniformMatrix4fv(glGetUniformLocation(p,"matrix"),1,0,matrix);
    int dim=glGetUniformLocation(p,"dim");
    glEnable(0xc11);glScissor(639,359,3,3);
    glDrawArrays(4,0,3);
    if(pixel(640,360)!=255 || glGetError())return 179;
    glUniform1i(dim,-7);
    glGetUniformiv(p,dim,&n);
    glDrawArrays(4,0,3);
    unsigned half=pixel(640,360);
    if(n!=1 || (half!=0x800080 && half!=0x7f007f) || glGetError())return 180;
    glDisable(0xc11);
    glUseProgram(0);
    puts("uniform if/else, abs and division OK");
    if(compile(fs,"in vec4 v; out vec4 color; void main(){color=v*v*v*v*v;}"))return 191;
    if(compile(fs,"in vec4 v; uniform vec4 a; uniform vec4 b; out vec4 c; void main(){c=v*v+a+b;}"))return 210;
    if(compile(fs,"in vec4 v; out vec4 c; void main(){c=v+v+v+v+v+v+v+v+v+v+v+v+v+v+v;}"))return 211;
    if(compile(fs,"out vec4 color; void main(){vec3 x=vec4(1.0);color=x;}"))return 192;
    if(compile(fs,"out vec4 color; void main(){color=((((((((((((((vec4(1.0)))))))))))))));}"))return 193;

    const char *fragments[]={
        "#version 150\nin vec4 v; uniform vec4 scale; out vec4 color; void main(){color=v*scale;}",
        "in vec4 v; out vec4 color; void main(){color=v*v;}",
        "in vec4 v; out vec4 color; void main(){color=v+v;}",
        "in vec4 v; out vec4 color; void main(){color=min(v,vec4(0.125));}",
        "in vec4 v; out vec4 color; void main(){color=max(v,vec4(0.75));}",
        "in vec4 v; out vec4 color; void main(){color=vec4(1.0)-v;}"};
    for(int i=0;i<6;i++){
        if(!compile(fs,fragments[i])) return 36+i;
        glLinkProgram(p);
        glGetProgramiv(p,0x8b82,&ok);
        if(!ok || glGetAttribLocation(p,"position")!=3) return 40;
        glUseProgram(p);
        glUniformMatrix4fv(glGetUniformLocation(p,"matrix"),1,0,matrix);
        if(glGetError()) return 41;
        if(!i){
            int scale=glGetUniformLocation(p,"scale");
            glUniform4f(scale,1,1,1,1);
            unsigned packed;
            glGenBuffers(1,&packed);
            glBindBuffer(0x8892,packed);
            short colors[]={-32768,32767,0,-32768,32767,0,-32768,32767,0};
            glBufferData(0x8892,sizeof colors,colors,0x88e4);
            glVertexAttribPointer(1,3,0x1402,1,0,0);
            glDrawArrays(4,0,3);
            if(pixel(640,360)!=0xff00 || glGetError())return 169;
            unsigned char indices[]={1,0,0,1,0,0,1,0,0};
            glBufferData(0x8892,sizeof indices,indices,0x88e4);
            glVertexAttribPointer(1,3,0x1401,0,0,0);
            glDrawArrays(4,0,3);
            if(pixel(640,360)!=255 || glGetError())return 170;
            glBindBuffer(0x8892,b[0]);
            glVertexAttribPointer(1,4,0x1406,0,32,(void*)16);
            glDeleteBuffers(1,&packed);
            puts("signed normalized and raw vertex inputs OK");
            glDisableVertexAttribArray(1);
            glVertexAttrib4Nub(1,0,255,0,255);
            glDrawArrays(4,0,3);
            if(pixel(640,360)!=0xff00 || glGetError()) return 125;
            glVertexAttrib4f(1,1,0,0,1);
            glDrawArrays(4,0,3);
            if(pixel(640,360)!=255 || glGetError()) return 126;
            glEnableVertexAttribArray(1);
            glUniform4f(scale,1,1,0,1);
            glDrawElements(4,3,0x1403,0);
            if(pixel(640,360)!=255 || glGetError()) return 42;
            glUniform4f(scale,0,1,1,1);
            glDrawArrays(4,0,3);
            if(pixel(640,360)!=0xff0000 || glGetError()) return 43;
            glDrawElements(4,4,0x1403,0);
            if(glGetError()!=0x502) return 44;
            unsigned short *map=glMapBuffer(0x8893,0x88ba);
            glGetBufferParameteriv(0x8893,0x88bc,&ok);
            if(!map || !ok || map[2]!=2) return 50;
            glDrawElements(4,3,0x1403,0);
            if(glGetError()!=0x502) return 51;
            map[2]=9;
            if(!glUnmapBuffer(0x8893)) return 52;
            glGetBufferSubData(0x8893,4,2,idx+2);
            if(idx[2]!=9 || glGetError()) return 53;
            glDrawElements(4,3,0x1403,0);
            if(glGetError()!=0x502) return 54;
            glBufferSubData(0x8893,5,2,idx);
            if(glGetError()!=0x501) return 55;
            vertices[4]=vertices[20]=0;
            glBufferSubData(0x8892,0,sizeof vertices,vertices);
        } else {
            glDrawArrays(4,0,3);
            int r=pixel(640,360)&255, expected=i==1?16:i==2?128:i==3?32:191;
            if(r<expected-1 || r>expected+1 || glGetError()) return 45+i;
        }
        glUseProgram(0);
    }
    if(!compile(vs,"in vec4 position; in vec4 tint; uniform mat4 matrix; out vec4 v;"
                   "void main(){vec4 clip=matrix*(position+vec4(0.0));"
                   "gl_Position=clip;v=clamp(tint*2.0-vec4(1.0),0.0,1.0);}") ||
       !compile(fs,"in vec4 v; out vec4 color; uniform float gain;"
                   "void main(){float scale=0.25+0.5*abs(-gain);"
                   "vec4 x=(v+vec4(0.25))*scale; color=x*x;}"))return 194;
    glLinkProgram(p);
    glUseProgram(p);
    glUniformMatrix4fv(glGetUniformLocation(p,"matrix"),1,0,matrix);
    int gain=glGetUniformLocation(p,"gain");
    glEnable(0xc11);glScissor(639,359,3,3);
    for(int i=0;i<2;i++){
        glUniform1f(gain,i?1.5:0.5);
        glDrawArrays(4,0,3);
        int r=pixel(640,360)&255,expected=i?64:16;
        if(r<expected-1 || r>expected+1 || glGetError())return 195+i;
    }
    glDisable(0xc11);
    glUseProgram(0);
    puts("nested expressions, locals and per-pixel square OK");
    const char *nested[]={
        "in vec4 v; out vec4 c; void main(){c=v*v+v;}",
        "in vec4 v; out vec4 c; void main(){vec4 sq=v*v; c=sq+sq;}",
        "in vec4 v; out vec4 c; void main(){c=max(v*v,vec4(0.125))+v;}",
        "in vec4 v; out vec4 c; void main(){c=abs(v*v-v);}",
        "in vec4 v; out vec4 c; void main(){c=v*dot(v,vec4(1,0,0,0));}"};
    int expectedRed[]={80,32,96,48,16};
    glEnable(0xc11);glScissor(639,359,3,3);
    for(int i=0;i<5;i++){
        if(!compile(fs,nested[i]))return 198+i;
        glLinkProgram(p);
        glUseProgram(p);
        glUniformMatrix4fv(glGetUniformLocation(p,"matrix"),1,0,matrix);
        glDrawArrays(4,0,3);
        int r=pixel(640,360)&255;
        if(r<expectedRed[i]-1 || r>expectedRed[i]+1 || glGetError()){
            printf("pixel code %d red %d\n",i,r);
            return 202+i;
        }
        glUseProgram(0);
    }
    glDisable(0xc11);
    puts("post-interpolation arithmetic and shared results OK");
    if(!compile(fs,"in vec4 v; out vec4 c; void main(){"
                   "vec4 shade=mix(v,vec4(0.75),0.5); c=shade*shade;}"))return 206;
    glLinkProgram(p);
    glUseProgram(p);
    glUniformMatrix4fv(glGetUniformLocation(p,"matrix"),1,0,matrix);
    glEnable(0xc11);glScissor(639,359,3,3);
    glDrawArrays(4,0,3);
    int mixed=pixel(640,360)&255;
    if(mixed<63 || mixed>65 || glGetError())return 207;
    glDisable(0xc11);
    glUseProgram(0);
    puts("clamp and mix lowering OK");
    if(!compile(fs,"in vec4 v; out vec4 c; void main(){if(v.r<0.25)c=vec4(1,0,0,1);else c=vec4(0,1,0,1);}"))return 233;
    glLinkProgram(p);
    glUseProgram(p);
    glUniformMatrix4fv(glGetUniformLocation(p,"matrix"),1,0,matrix);
    glEnable(0xc11);glScissor(500,350,280,20);
    glDrawArrays(4,0,3);
    unsigned x0=pixel(510,360),x1=pixel(770,360);
    if(x0!=255 || x1!=0xff00 || glGetError()){printf("select %x %x\n",x0,x1);return 234;}
    glDisable(0xc11);
    glUseProgram(0);
    puts("per-pixel selection OK");
    if(!compile(fs,"in vec4 v; uniform vec3 axis; out vec4 c; void main(){"
                   "float d=dot(axis,axis); c=v*d;}"))return 221;
    glLinkProgram(p);
    glUseProgram(p);
    glUniformMatrix4fv(glGetUniformLocation(p,"matrix"),1,0,matrix);
    glUniform3f(glGetUniformLocation(p,"axis"),0,0,0.5);
    glEnable(0xc11);glScissor(639,359,3,3);
    glDrawArrays(4,0,3);
    if((pixel(640,360)&255)!=16 || glGetError())return 222;
    glDisable(0xc11);
    glUseProgram(0);
    if(compile(fs,"in vec4 v; uniform vec3 u; out vec4 c; void main(){c=v*dot(u,v);}"))return 223;
    if(!compile(vs,"in vec4 position; uniform mat4 matrix; uniform vec3 axis;"
                   "out vec3 v; void main(){gl_Position=matrix*position;v=axis;}") ||
       !compile(fs,"in vec3 v; out vec4 c; void main(){c=vec4(1.0)*dot(v,v);}"))return 224;
    glLinkProgram(p);
    glUseProgram(p);
    glUniformMatrix4fv(glGetUniformLocation(p,"matrix"),1,0,matrix);
    glUniform3f(glGetUniformLocation(p,"axis"),0,0,0.5);
    glEnable(0xc11);glScissor(639,359,3,3);
    glDrawArrays(4,0,3);
    int dot=pixel(640,360)&255;
    if(dot<63 || dot>64 || glGetError())return 225;
    glDisable(0xc11);
    glUseProgram(0);
    puts("vector dot products OK");
    if(!compile(fs,"in vec3 v; uniform float amount; out vec4 c; void main(){"
                   "if(amount>=0.5){c=vec4(1.0)*dot(normalize(v),v);}else{c=vec4(0.0);}}"))return 226;
    glLinkProgram(p);
    glUseProgram(p);
    glUniformMatrix4fv(glGetUniformLocation(p,"matrix"),1,0,matrix);
    glUniform3f(glGetUniformLocation(p,"axis"),0.3,0.4,0);
    glEnable(0xc11);glScissor(639,359,3,3);
    for(int i=0;i<2;i++){
        glUniform1f(glGetUniformLocation(p,"amount"),i*0.5);
        glDrawArrays(4,0,3);
        int light=pixel(640,360)&255;
        if(light<127*i || light>128*i || glGetError()){printf("light %d\n",light);return 227;}
    }
    glUseProgram(0);
    puts("normalized lighting and uniform threshold OK");
#ifndef DIFFUSE_BODY
#define DIFFUSE_BODY "float diffuse=clamp(dot(surfacenormal,lightnormal),0.0,1.0);"
#define SHADOW_CALL "texture(shadow,v)"
#endif
    if(!compile(fs,"in vec3 v; uniform vec3 sun; uniform bool off; out vec4 c; void main(){"
                   "vec3 surfacenormal=normalize(v); vec3 lightnormal=sun;" DIFFUSE_BODY
                   "c=vec4(0.0); if(!off)c=vec4(1.0)*diffuse;}"))return 231;
    glLinkProgram(p);
    glUseProgram(p);
    glUniformMatrix4fv(glGetUniformLocation(p,"matrix"),1,0,matrix);
    glUniform3f(glGetUniformLocation(p,"axis"),0.3,0.4,0);
    for(int i=0;i<3;i++){
        glUniform3f(glGetUniformLocation(p,"sun"),i==1?-1:1,0,0);
        glUniform1i(glGetUniformLocation(p,"off"),i==2);
        glDrawArrays(4,0,3);
        int diffuse=pixel(640,360)&255;
        if(diffuse!=(i?0:153) || glGetError()){printf("diffuse %d\n",diffuse);return 232;}
    }
    glUseProgram(0);
    puts("directional diffuse lighting OK");
#ifdef SPEC_BODY
    if(!compile(fs,"in vec3 v; uniform vec3 lightnormal; uniform vec3 eyenormal; uniform float gloss; out vec4 c;"
        "void main(){vec3 surfacenormal=v;" SPEC_BODY "c=vec4(1.0)*specular;}"))return 235;
    glLinkProgram(p);
    glUseProgram(p);
    glUniformMatrix4fv(glGetUniformLocation(p,"matrix"),1,0,matrix);
    glUniform3f(glGetUniformLocation(p,"axis"),0.6,0.8,0);
    glUniform3f(glGetUniformLocation(p,"lightnormal"),1,0,0);
    glUniform3f(glGetUniformLocation(p,"eyenormal"),1,0,0);
    glUniform1f(glGetUniformLocation(p,"gloss"),1);
    glDrawArrays(4,0,3);
    int spec=pixel(640,360)&255;
    if(spec<91 || spec>93 || glGetError()){printf("spec %d\n",spec);return 236;}
    glUseProgram(0);
    puts("DarkPlaces specular OK");
#endif
    if(!compile(fs,"in vec3 v; uniform sampler2DShadow shadow; out vec4 c;"
                   "void main(){c=vec4(1.0)*" SHADOW_CALL ";}"))return 228;
    glLinkProgram(p);
    glUseProgram(p);
    glUniformMatrix4fv(glGetUniformLocation(p,"matrix"),1,0,matrix);
    glUniform1i(glGetUniformLocation(p,"shadow"),0);
    unsigned shadow;
    float depths[]={0.25,0.75};
    glGenTextures(1,&shadow);
    glActiveTexture(0x84c0);
    glBindTexture(0xde1,shadow);
    glTexParameteri(0xde1,0x2800,0x2600);
    glTexParameteri(0xde1,0x2801,0x2600);
    glTexImage2D(0xde1,0,0x81a6,2,1,0,0x1902,0x1406,depths);
    glDrawArrays(4,0,3);
    if(glGetError()!=0x502)return 229;
    glTexParameteri(0xde1,0x884c,0x884e);
    glTexParameteri(0xde1,0x884d,0x203);
    for(int i=0;i<2;i++){
        glUniform3f(glGetUniformLocation(p,"axis"),0.25+i*0.5,0.5,0.5);
        glDrawArrays(4,0,3);
        unsigned visible=pixel(640,360);
        if(visible!=i*0xffffff || glGetError()){printf("shadow %x\n",visible);return 230;}
    }
    glTexParameteri(0xde1,0x2800,0x2601);
    glTexParameteri(0xde1,0x2801,0x2601);
    glUniform3f(glGetUniformLocation(p,"axis"),0.375,0.5,0.6);
    glDrawArrays(4,0,3);
    int pcf=pixel(640,360)&255;
    if(pcf<63 || pcf>65 || glGetError()){printf("pcf %d\n",pcf);return 237;}
    float grid[]={0.1,0.1,0.1,0.9};
    glTexImage2D(0xde1,0,0x81a6,2,2,0,0x1902,0x1406,grid);
    glUniform3f(glGetUniformLocation(p,"axis"),0.375,0.625,0.5);
    glDrawArrays(4,0,3);
    pcf=pixel(640,360)&255;
    if(pcf<47 || pcf>49 || glGetError()){printf("grid %d\n",pcf);return 244;}
    glDeleteTextures(1,&shadow);
    glDisable(0xc11);
    glUseProgram(0);
    puts("nearest and four-tap shadow comparison OK");
    if(!compile(vs,"in vec4 position; in vec4 tint; uniform mat4 matrix;"
                   "out vec4 v; void main(){gl_Position=matrix*position; v=tint;}") ||
       !compile(fs,fragments[5]))return 197;
    glLinkProgram(p);
    glUseProgram(p);
    glUniformMatrix4fv(glGetUniformLocation(p,"matrix"),1,0,matrix);
    glUseProgram(0);
    unsigned cube;
    int bound_cube;
    glActiveTexture(0x84df);
    glGenTextures(1,&cube);
    glBindTexture(0x8513,cube);
    glGetIntegerv(0x8514,&bound_cube);
    if(bound_cube!=(int)cube)return 245;
    glTexParameteri(0x8513,0x8072,0x812f);
    glTexImage2D(0x8515,0,0x1908,2,1,0,0x1908,0x1401,0);
    if(glGetError()!=0x501)return 246;
    for(unsigned face=0;face<6;face++){
        unsigned rgba=0xff000010+face, data[]={rgba,rgba,rgba,rgba};
        glTexImage2D(0x8515+face,0,0x1908,2,2,0,0x1908,0x1401,data);
        if(face==0){
            glGenerateMipmap(0x8513);
            if(glGetError()!=0x502)return 247;
        }
    }
    glGenerateMipmap(0x8513);
    for(unsigned face=0;face<6;face++){
        unsigned rgba=0;
        glGetTexImage(0x8515+face,1,0x1908,0x1401,&rgba);
        if(rgba!=0xff000010+face || glGetError())return 248;
    }
    glDeleteTextures(1,&cube);
    glGetIntegerv(0x8514,&bound_cube);
    if(bound_cube || glGetError())return 249;
    glActiveTexture(0x84c0);
    puts("six cube faces and mip chains OK");
    unsigned fb,tex;
    glGenFramebuffers(1,&fb);
    glBindFramebuffer(0x8d40,fb);
    if(glCheckFramebufferStatus(0x8d40)!=0x8cd7) return 56;
    glClear(0x4000);
    if(glGetError()!=0x506) return 57;
    { unsigned char blocks[16]={129},saved[16];
    unsigned dims[2],layers[8]={0},green=0xff00ff00;
    glGenTextures(2,dims);
    glBindTexture(0xde0,dims[0]);
    glTexImage1D(0xde0,0,0x1908,1,0,0x1908,0x1401,&green);
    glFramebufferTexture1D(0x8d40,0x8ce0,0xde0,dims[0],0);
    if(pixel(0,0)!=0xff00 || glGetError())return 160;
    glBindTexture(0x806f,dims[1]);
    glCompressedTexImage3D(0x806f,0,0x83f0,2,2,2,0,16,blocks);
    glCompressedTexSubImage3D(0x806f,0,0,0,1,2,2,1,0x83f0,8,blocks);
    glGetCompressedTexImage(0x806f,0,saved);
    if(saved[8]!=129 || glGetError())return 161;
    glTexImage3D(0x806f,0,0x1908,2,2,2,0,0x1908,0x1401,layers);
    glCopyTexSubImage3D(0x806f,0,0,0,1,0,0,1,1);
    glTexSubImage3D(0x806f,0,1,1,0,1,1,1,0x1908,0x1401,&green);
    glFramebufferTexture3D(0x8d40,0x8ce0,0x806f,dims[1],0,1);
    if(pixel(0,0)!=0xff00 || glGetError())return 162;
    glFramebufferTextureLayer(0x8d40,0x8ce0,dims[1],0,0);
    if(pixel(0,0)!=0 || pixel(1,1)!=0xff00 || glGetError())return 163;
    glFramebufferTextureLayer(0x8d40,0x8ce0,0,0,0);
    glDeleteTextures(2,dims);
    puts("1D and 3D texture layers OK");
    }
    glActiveTexture(0x84c1);
    glGenTextures(1,&tex);
    glBindTexture(0xde1,tex);
    glFramebufferTexture2D(0x8d40,0x8ce0,0xde1,tex,0);
    if(glCheckFramebufferStatus(0x8d40)!=0x8cd6) return 58;
    glTexImage2D(0xde1,0,0x8058,32,16,0,0x1908,0x1401,0);
    glTexParameteri(0xde1,0x2801,0x2600);
    glTexParameteri(0xde1,0x2800,0x2600);
    if(glCheckFramebufferStatus(0x8d40)!=0x8cd5) return 59;
    unsigned rb;
    glGenRenderbuffers(1,&rb);
    glBindRenderbuffer(0x8d41,rb);
    glRenderbufferStorage(0x8d41,0x88f0,4,4);
    glGetRenderbufferParameteriv(0x8d41,0x8d54,&n);
    if(!glIsFramebuffer(fb)||!glIsRenderbuffer(rb)||n!=24)return 138;
    glFramebufferRenderbuffer(0x8d40,0x8d00,0x8d41,rb);
    glFramebufferRenderbuffer(0x8d40,0x8d20,0x8d41,rb);
    if(glCheckFramebufferStatus(0x8d40)!=0x8cd6)return 66;
    glClear(0x4500);
    if(glGetError()!=0x506)return 67;
    glRenderbufferStorage(0x8d41,0x88f0,32,16);
    if(glCheckFramebufferStatus(0x8d40)!=0x8cd5)return 68;
    glDrawBuffer(0x8ce0);
    glReadBuffer(0x8ce0);
    glClearStencil(37);
    glClearDepth(.25);
    glEnable(0xb71);
    glViewport(0,0,32,8);
    glClearColor(0,0,1,1);
    glClear(0x4500);
    glUseProgram(p);
    unsigned qid,samples;
    glGenQueries(1,&qid);
    if(glIsQuery(qid))return 153;
    glBeginQuery(0x8914,qid);
    glGetQueryiv(0x8914,0x8865,&n);
    if(n!=(int)qid)return 154;
    glDrawArrays(4,0,3);
    glEndQuery(0x8914);
    glGetQueryObjectiv(qid,0x8866,&n);
    if(n || !glIsQuery(qid))return 155;
    if(pixel(16,3)!=0xff0000)return 69;
    glClearDepth(1);
    glClear(0x100);
    glBeginQuery(0x8914,qid);
    glDrawArrays(4,0,3);
    glEndQuery(0x8914);
    glGetQueryObjectuiv(qid,0x8866,&samples);
    glDeleteQueries(1,&qid);
    if(samples!=256 || glIsQuery(qid) || glGetError())return 156;
    puts("occlusion rejected 256 then passed 256 OK");
    float z=0;
    unsigned char stencil[4]={0};
    glReadPixels(16,3,1,1,0x1902,0x1406,&z);
    glReadPixels(16,3,1,1,0x1901,0x1401,stencil);
    if(z<.499 || z>.501 || stencil[0]!=37 || glGetError())return 70;
    glDisable(0xb71);
    glDeleteRenderbuffers(1,&rb);
    glUseProgram(0);
    if(pixel(16,13)!=0xff0000 || (pixel(16,3)&0xffff00)!=0xff00 || glGetError()) return 60;
    glBindFramebuffer(0x8d40,0);
    glViewport(0,0,1280,720);
    glActiveTexture(0x84c0);
    if(!compile(vs,"#version 150 core\nin vec4 position; in vec2 tint; out vec2 uv;"
                   "void main(){gl_Position=position; uv=tint;}") ||
       !compile(fs,"#version 150\n/* second pass */ in vec2 uv; uniform sampler2D image;"
                   "uniform vec4 mask; out vec4 color; void main(){color=texture(image,uv)*mask;}")) return 61;
    glLinkProgram(p);
    glGetProgramiv(p,0x8b82,&ok);
    if(!ok)return 62;
    glUseProgram(p);
    glUniform1i(glGetUniformLocation(p,"image"),1);
    glUniform4f(glGetUniformLocation(p,"mask"),0,1,1,1);
    vertices[12]=2;
    vertices[21]=2;
    glBufferSubData(0x8892,0,sizeof vertices,vertices);
    glDrawArrays(4,0,3);
    if(pixel(640,180)!=0xff00 || pixel(640,540)!=0xff0000 || glGetError()) return 63;
    glUseProgram(0);
    // Bind by name even though the stages declare the varyings in reverse order.
    if(!compile(vs,"in vec4 position; in vec2 tint; in vec4 weights; uniform vec3 mask; uniform vec2 offset;"
                   "out vec2 uv; out vec4 light; void main(){gl_Position=position;"
                   "uv=tint+offset; light=weights*vec4(mask,1.0);}") ||
       !compile(fs,"in vec4 light; in vec2 uv; uniform sampler2D image;"
                   "out vec4 color;void main(){color=light * texture (image,uv);}"))return 71;
    glBindAttribLocation(p,2,"weights");
    glVertexAttribPointer(2,4,0x1406,0,32,(void*)16);
    glEnableVertexAttribArray(2);
    glLinkProgram(p);
    glGetProgramiv(p,0x8b82,&ok);
    if(!ok)return 72;
    glUseProgram(p);
    glUniform1i(glGetUniformLocation(p,"image"),1);
    glUniform3f(glGetUniformLocation(p,"mask"),0,1,.5);
    glUniform1f(glGetUniformLocation(p,"offset"),1);
    if(glGetError()!=0x502)return 74;
    glUniform2f(glGetUniformLocation(p,"offset"),0,0);
    glDrawArrays(4,0,3);
    unsigned green=pixel(640,180),blue=pixel(640,540);
    if(green<0x3f00 || green>0x4100 || blue<0x7f0000 || blue>0x810000 || glGetError())return 73;
    glUniform2fv(glGetUniformLocation(p,"offset"),1,(float[]){0,.5});
    glDrawArrays(4,0,3);
    if(pixel(640,180)!=blue || glGetError())return 75;
    glUseProgram(0);
    if(!compile(fs,"in vec2 uv; uniform sampler2D image; uniform float gain;"
                   "out vec4 color; void main(){color=texture(image,uv)*gain;}")) return 76;
    glLinkProgram(p);
    glUseProgram(p);
    glUniform1i(glGetUniformLocation(p,"image"),1);
    glUniform1fv(glGetUniformLocation(p,"gain"),1,(float[]){.25});
    glDrawArrays(4,0,3);
    if(pixel(640,540)!=0x400000 || glGetError())return 77;
    glUseProgram(0);
    // Generic textured shader pattern, with the UVs packed in a vec4.
    if(!compile(vs,"in vec4 position; in vec4 tint; out vec2 uv; out vec4 light;"
                   "void main(){uv=tint.xy; light=vec4(1.0); gl_Position=position;}") ||
       !compile(fs,"in vec2 uv; in vec4 light; uniform sampler2D image; out vec4 color;"
                   "void main(){color=light; color *= texture(image,uv);}"))return 78;
    glLinkProgram(p);
    glUseProgram(p);
    glUniform1i(glGetUniformLocation(p,"image"),1);
    glDrawArrays(4,0,3);
    unsigned unmodulated=pixel(640,180);
    if(pixel(640,540)!=0xff0000 || glGetError())return 79;
    glUseProgram(0);

    if(!compile(fs,"in vec2 uv; uniform sampler2D image; out vec4 color;"
                   "void main(){color=texture(image,uv); if(color.a < 0.5) discard;}"))return 181;
    glLinkProgram(p);
    glUseProgram(p);
    glUniform1i(glGetUniformLocation(p,"image"),1);
    glEnable(0xc11);glScissor(639,170,3,380);
    glClearColor(1,0,0,1);glClear(0x4000);
    glDrawArrays(4,0,3);
    if(pixel(640,180)!=255 || pixel(640,540)!=0xff0000 || glGetError())return 182;
    glDisable(0xc11);
    glUseProgram(0);
    puts("fragment alpha discard OK");

#ifdef DP_VERTEX
    if(!upstream(vs,DP_VERTEX) || !upstream(fs,DP_FRAGMENT))return 85;
    glBindFragDataLocation(p,0,"dp_FragColor");
    glGetIntegerv(0x8869,&n);
    if(n!=16)return 171;
    glBindAttribLocation(p,9,"Attrib_SkeletalWeight");
    glBindAttribLocation(p,3,"Attrib_Position");
    glBindAttribLocation(p,1,"Attrib_TexCoord0");
    glBindAttribLocation(p,15,"Attrib_Color");
    glVertexAttribPointer(15,4,0x1406,0,32,(void*)16);
    glEnableVertexAttribArray(15);
    glLinkProgram(p);
    glGetProgramiv(p,0x8b82,&ok);
    if(!ok || glGetFragDataLocation(p,"dp_FragColor")!=0)return 86;
    glUseProgram(p);
    glUniformMatrix4fv(glGetUniformLocation(p,"ModelViewProjectionMatrix"),1,0,matrix);
    glUniform1i(glGetUniformLocation(p,"Texture_First"),1);
    glDrawArrays(4,0,3);
    green=(pixel(640,180)>>8)&255;
    if(green<63 || green>65 || pixel(640,540)!=0xff0000 || glGetError())return 87;
    glUseProgram(0);
    puts("DarkPlaces generic diffuse tint OK");
    const char *materialvs[]={FLAT_VERTEX,VERTEXCOLOR_VERTEX};
    const char *materialfs[]={FLAT_FRAGMENT,VERTEXCOLOR_FRAGMENT};
    glEnable(0xc11);glScissor(639,179,3,3);
    for(int i=0;i<2;i++){
        if(!upstream(vs,materialvs[i])||!upstream(fs,materialfs[i]))return 238+i;
        glLinkProgram(p);
        glUseProgram(p);
        glUniformMatrix4fv(glGetUniformLocation(p,"ModelViewProjectionMatrix"),1,0,matrix);
        glUniformMatrix4fv(glGetUniformLocation(p,"TexMatrix"),1,0,matrix);
        glUniform1i(glGetUniformLocation(p,"Texture_Color"),1);
        glUniform1f(glGetUniformLocation(p,"Alpha"),0.5);
        glUniform3f(glGetUniformLocation(p,"Color_Ambient"),0,0.25,0);
        if(i)glUniform3f(glGetUniformLocation(p,"Color_Diffuse"),0,1,0);
        glDrawArrays(4,0,3);
        unsigned material=pixel(640,180);
        int g=(material>>8)&255;
        if(g<63+64*i || g>65+64*i || (material&0xff00ff)||glGetError()){printf("material %x\n",material);return 240+i;}
        glUseProgram(0);
    }
    glDisable(0xc11);
    puts("DarkPlaces flat and vertex color materials OK");
    if(!upstream(vs,POST_VERTEX) || !upstream(fs,POST_FRAGMENT))return 208;
    glLinkProgram(p);
    glUseProgram(p);
    glUniformMatrix4fv(glGetUniformLocation(p,"ModelViewProjectionMatrix"),1,0,matrix);
    glUniform1i(glGetUniformLocation(p,"Texture_First"),1);
    glEnable(0xc11);glScissor(639,179,3,3);
    glDrawArrays(4,0,3);
    if(pixel(640,180)!=unmodulated || (unmodulated&0xffff00)!=0xff00 || glGetError())return 209;
    glDisable(0xc11);
    glUseProgram(0);
    puts("DarkPlaces basic postprocess OK");
    if(!upstream(vs,TINT_VERTEX) || !upstream(fs,TINT_FRAGMENT))return 215;
    glLinkProgram(p);
    glUseProgram(p);
    glUniformMatrix4fv(glGetUniformLocation(p,"ModelViewProjectionMatrix"),1,0,matrix);
    glUniform1i(glGetUniformLocation(p,"Texture_First"),1);
    glUniform4f(glGetUniformLocation(p,"ViewTintColor"),0,0,1,0.5);
    glEnable(0xc11);glScissor(639,179,3,3);
    glDrawArrays(4,0,3);
    unsigned tinted=pixel(640,180);
    if((tinted>>16)<127 || (tinted>>16)>128 || ((tinted>>8)&255)<127 ||
       ((tinted>>8)&255)>128 || glGetError())return 216;
    glDisable(0xc11);
    glUseProgram(0);
    puts("DarkPlaces view tint OK");
    if(!upstream(vs,ALPHA_VERTEX) || !upstream(fs,ALPHA_FRAGMENT))return 164;
    glLinkProgram(p);
    glUseProgram(p);
    glUniformMatrix4fv(glGetUniformLocation(p,"ModelViewProjectionMatrix"),1,0,matrix);
    glUniform1i(glGetUniformLocation(p,"Texture_First"),1);
    glUniform1f(glGetUniformLocation(p,"Alpha"),0.5);
    glDrawArrays(4,0,3);
    unsigned rgba=0;
    glReadPixels(640,540,1,1,0x1908,0x1401,&rgba);

    if((rgba>>24)<127 || (rgba>>24)>128 || glGetError())return 165;
    glUseProgram(0);
    puts("DarkPlaces generic alpha scaling OK");
    if(!upstream(vs,RGB_VERTEX) || !upstream(fs,RGB_FRAGMENT))return 167;
    glLinkProgram(p);
    glUseProgram(p);
    glUniformMatrix4fv(glGetUniformLocation(p,"ModelViewProjectionMatrix"),1,0,matrix);
    glUniform1i(glGetUniformLocation(p,"Texture_First"),1);
    glDrawArrays(4,0,3);
    glReadPixels(640,180,1,1,0x1908,0x1401,&rgba);
    green=(rgba>>8)&255;
    if(green<63 || green>65 || (rgba>>24)!=255 || glGetError())return 168;
    glUseProgram(0);
    const char *dualvs[]={MOD_VERTEX,GLOW_VERTEX,MIX_VERTEX};
    const char *dualfs[]={MOD_FRAGMENT,GLOW_FRAGMENT,MIX_FRAGMENT};
    unsigned overlay,texel=0x80008000;
    glGenTextures(1,&overlay);
    glActiveTexture(0x84c0);
    glBindTexture(0xde1,overlay);
    glTexParameteri(0xde1,0x2801,0x2600);
    glTexImage2D(0xde1,0,0x1908,1,1,0,0x1908,0x1401,&texel);
    if(!upstream(vs,LIGHTMAP_VERTEX)||!upstream(fs,LIGHTMAP_FRAGMENT))return 242;
    glBindAttribLocation(p,5,"Attrib_TexCoord4");
    glLinkProgram(p);
    glUseProgram(p);
    glUniformMatrix4fv(glGetUniformLocation(p,"ModelViewProjectionMatrix"),1,0,matrix);
    glUniformMatrix4fv(glGetUniformLocation(p,"TexMatrix"),1,0,matrix);
    glUniform1i(glGetUniformLocation(p,"Texture_Color"),1);
    glUniform1i(glGetUniformLocation(p,"Texture_Lightmap"),0);
    glUniform1f(glGetUniformLocation(p,"Alpha"),1);
    glUniform3f(glGetUniformLocation(p,"Color_Ambient"),0,0.25,0);
    glEnable(0xc11);glScissor(639,179,3,3);
    for(int i=0;i<2;i++){
        glUniform3f(glGetUniformLocation(p,"Color_Diffuse"),0,i,0);
        glDrawArrays(4,0,3);
        int g=(pixel(640,180)>>8)&255;
        if(g<63+i*128 || g>65+i*128 || glGetError()){printf("lightmap %d %d\n",i,g);return 243;}
    }
    glDisable(0xc11);
    glUseProgram(0);
    puts("DarkPlaces lightmap material OK");
    glBindAttribLocation(p,4,"Attrib_TexCoord1");
    glVertexAttrib4f(4,0,0,0,1);
    glEnable(0xc11); glScissor(639,539,3,3);
    for(int pass=0;pass<3;pass++){
        if(!upstream(vs,dualvs[pass]) || !upstream(fs,dualfs[pass]))return 172+pass;
        glLinkProgram(p);
        glUseProgram(p);
        glUniformMatrix4fv(glGetUniformLocation(p,"ModelViewProjectionMatrix"),1,0,matrix);
        glUniform1i(glGetUniformLocation(p,"Texture_First"),1);
        glUniform1i(glGetUniformLocation(p,"Texture_Second"),0);
        glDrawArrays(4,0,3);
        unsigned actual=pixel(640,540);
        unsigned expected[]={0,0xff8000,0x7f4000};
        if(actual!=expected[pass] || glGetError()){printf("dual %x\n",actual);return 175+pass;}
        glUseProgram(0);
    }
    if(!upstream(vs,BLOOM_VERTEX) || !upstream(fs,BLOOM_FRAGMENT))return 217;
    glBindAttribLocation(p,5,"Attrib_TexCoord4");
    glLinkProgram(p);
    glUseProgram(p);
    glUniformMatrix4fv(glGetUniformLocation(p,"ModelViewProjectionMatrix"),1,0,matrix);
    glUniform1i(glGetUniformLocation(p,"Texture_First"),1);
    glUniform1i(glGetUniformLocation(p,"Texture_Second"),0);
    glUniform4f(glGetUniformLocation(p,"BloomColorSubtract"),1,0.25,0,0);
    glDrawArrays(4,0,3);
    unsigned bloom=pixel(640,540);
    if(bloom!=0xff4000 || glGetError()){printf("bloom %x\n",bloom);return 218;}
    unsigned levels[]={0x80008000,0x8000ff00};
    glTexImage2D(0xde1,0,0x1908,1,2,0,0x1908,0x1401,levels);
    glVertexAttrib4f(5,0,.75,0,1);
    glDrawArrays(4,0,3);
    if(pixel(640,540)!=0xffbf00 || glGetError())return 220;
    glUseProgram(0);
    puts("DarkPlaces bloom subtraction OK");
    if(!upstream(vs,MIX_VERTEX))return 219;
    // Sample different rows on each unit. The second coordinate is constant.
    unsigned rows[]={0xff0000ff,0xff00ff00};
    glTexParameteri(0xde1,0x2800,0x2600);
    glTexImage2D(0xde1,0,0x1908,1,2,0,0x1908,0x1401,rows);
    glVertexAttrib4f(4,0,.25,0,1);
    if(!compile(fs,"in vec2 TexCoord1; in vec2 TexCoord2;"
                   "uniform sampler2D right; uniform sampler2D left; out vec4 color;"
                   "void main(){color=texture(left,TexCoord1)+texture(right,TexCoord2);}"))return 183;
    glLinkProgram(p);
    glUseProgram(p);
    glUniformMatrix4fv(glGetUniformLocation(p,"ModelViewProjectionMatrix"),1,0,matrix);
    glUniform1i(glGetUniformLocation(p,"left"),1);
    int right=glGetUniformLocation(p,"right");
    glGetIntegerv(0x8b4d,&n);
    if(n!=32)return 245;
    glActiveTexture(0x84c0+n);
    if(glGetError()!=0x500)return 246;
    glUniform1i(right,n);
    glValidateProgram(p);
    glGetProgramiv(p,0x8b83,&ok);
    if(ok)return 188;
    glDrawArrays(4,0,3);
    if(glGetError()!=0x502)return 189;
    glActiveTexture(0x84c0+31);
    glBindTexture(0xde1,overlay);
    glGetIntegerv(0x8069,&n);
    if(n!=overlay)return 247;
    glActiveTexture(0x84c0);
    glBindTexture(0xde1,0);
    glUniform1i(right,31);
    glValidateProgram(p);
    glGetProgramiv(p,0x8b83,&ok);
    if(!ok)return 190;
    glDrawArrays(4,0,3);
    if(pixel(640,540)!=0xff00ff || glGetError())return 184;
    glVertexAttrib4f(4,0,.75,0,1);
    glDrawArrays(4,0,3);
    if(pixel(640,540)!=0xffff00 || glGetError())return 185;
    glUseProgram(0);
    puts("independent sampler coordinates OK");
    glDisable(0xc11);
    glDeleteTextures(1,&overlay);
    glActiveTexture(0x84c0+31);
    glGetIntegerv(0x8069,&n);
    if(n || glGetError())return 248;
    glActiveTexture(0x84c0);
    puts("DarkPlaces two samplers multiply, glow and mix OK");
    glDisableVertexAttribArray(15);
    puts("DarkPlaces RGB modulation preserves alpha OK");
#endif
    glClearColor(0,0,1,1);
    glClear(0x4000);
    glEnable(0xc11);
    glScissor(0,0,2,4);
    glClearColor(1,0,0,1);
    glClear(0x4000);
    glDisable(0xc11);
    glBindFramebuffer(0x8ca9,fb);
    glBlitFramebuffer(0,0,4,4,0,0,1,1,0x4000,0x2601);
    if(pixel(0,0)!=255)return 80;
    glBlitFramebuffer(0,0,4,4,10,0,2,8,0x4000,0x2600);
    glBindFramebuffer(0x8ca8,fb);
    if(pixel(0,0)!=0x800080 || pixel(3,3)!=0xff0000 || pixel(8,3)!=255 || glGetError())return 81;
    unsigned pack;
    glGenBuffers(1,&pack);
    glBindBuffer(0x88eb,pack);
    glBufferData(0x88eb,12,0,0x88e1);
    glReadPixels(5,3,2,1,0x80e1,0x1401,(void*)5);
    if(glGetError()!=0x502)return 82;
    glReadPixels(5,3,2,1,0x80e1,0x1401,(void*)4);
    unsigned *pixels=glMapBuffer(0x88eb,0x88b8);
    if(!pixels || pixels[1]!=0xff0000ff || pixels[2]!=0xffff0000)return 83;
    glReadPixels(0,0,1,1,0x80e1,0x1401,0);
    if(glGetError()!=0x502 || !glUnmapBuffer(0x88eb))return 84;
    glDeleteBuffers(1,&pack);
    puts("blit and pixel pack OK");
    glDeleteTextures(1,&tex);
    if(glCheckFramebufferStatus(0x8d40)!=0x8cd7) return 64;
    glGenTextures(1,&tex);
    glBindTexture(0xde1,tex);
    glTexParameteri(0xde1,0x2801,0x2600);
    glTexParameteri(0xde1,0x2800,0x2600);
    glTexImage2D(0xde1,0,0x81a6,16,16,0,0x1902,0x1405,0);
    glFramebufferTexture2D(0x8d40,0x8d00,0xde1,tex,0);
    glDrawBuffer(0);
    glReadBuffer(0);
    if(glCheckFramebufferStatus(0x8d40)!=0x8cd5)return 88;
    glGetFramebufferAttachmentParameteriv(0x8d40,0x8d00,0x8cd1,&ok);
    if(ok!=(int)tex)return 105;
    glClearDepth(.8125);
    glClear(0x4500);
    glViewport(0,0,16,8);
    glEnable(0xb71);
    if(!compile(vs,"in vec4 position; in vec4 tint; out vec2 uv;"
                   "void main(){gl_Position=position; uv=tint.xy;}") ||
       !compile(fs,"out vec4 color; void main(){color=vec4(1.0);}"))return 89;
    glBindAttribLocation(p,3,"position");
    glBindAttribLocation(p,1,"tint");
    glLinkProgram(p);
    glUseProgram(p);
    glDrawArrays(4,0,3);
    glDisable(0xb71);
#ifdef DEPTH_VERTEX
    glClear(0x100);
    if(!upstream(vs,DEPTH_VERTEX) || !upstream(fs,DEPTH_FRAGMENT))return 102;
    glBindAttribLocation(p,3,"Attrib_Position");
    glLinkProgram(p);
    glGetProgramiv(p,0x8b82,&ok);
    if(!ok)return 103;
    glUseProgram(p);
    glUniformMatrix4fv(glGetUniformLocation(p,"ModelViewProjectionMatrix"),1,0,matrix);
    glEnable(0xb71);
    glDrawArrays(4,0,3);
    glDisable(0xb71);
#endif
    glReadPixels(8,3,1,1,0x1902,0x1406,&z);
    if(z!=.5f||glGetError())return 90;
    glReadPixels(8,12,1,1,0x1902,0x1406,&z);
    if(z!=.8125f||glGetError())return 91;
    pixel(8,3);
    if(glGetError()!=0x502)return 92;
    glBindFramebuffer(0x8d40,0);
    glViewport(0,0,1280,720);
#ifdef DEPTH_VERTEX
    puts("DarkPlaces depth pass OK");
    if(!compile(vs,"in vec4 position; in vec4 tint; out vec2 uv;"
                   "void main(){gl_Position=position; uv=tint.xy;}"))return 104;
    glBindAttribLocation(p,3,"position");
#endif
    if(!compile(fs,"in vec2 uv; uniform sampler2D image; out vec4 color;"
                   "void main(){color=texture(image,uv);}"))return 93;
    glLinkProgram(p);
    glUseProgram(p);
    glDrawArrays(4,0,3);
    if(pixel(640,180)!=128 || pixel(640,540)!=207 || glGetError())return 94;
    glUseProgram(0);
    glBindFramebuffer(0x8d40,fb);
    glDeleteTextures(1,&tex);
    if(glCheckFramebufferStatus(0x8d40)!=0x8cd7)return 95;
    puts("depth texture OK");
    unsigned pair[2], order[]={0x8ce1,0x8ce0};
    glGenTextures(2,pair);
    glDrawBuffers(2,order);
    glReadBuffer(0x8ce0);
    for(int i=0;i<2;i++){
        glBindTexture(0xde1,pair[i]);
        glTexImage2D(0xde1,0,0x8058,16,16,0,0x1908,0x1401,0);
        glFramebufferTexture2D(0x8d40,0x8ce0+i,0xde1,pair[i],0);
        if((glCheckFramebufferStatus(0x8d40)==0x8cd5)!=i)return 96;
    }
    glGetIntegerv(0x8825,&ok);
    if(ok!=0x8ce1)return 106;
    glGetFramebufferAttachmentParameteriv(0x8ca8,0x8ce1,0x8cd1,&ok);
    if(ok!=(int)pair[1])return 107;
    glViewport(0,0,16,16);
    if(!compile(fs,"out vec4 second; out vec4 first; void main(){"
                   "first=vec4(1,0,0,1); second=vec4(0,1,0,1);}"))return 97;
    glBindFragDataLocation(p,0,"first");
    glLinkProgram(p);
    if(glGetFragDataLocation(p,"second")!=1)return 166;
    glUseProgram(p);
    glDrawArrays(4,0,3);
    if(pixel(6,6)!=0xff00)return 98;
    glReadBuffer(0x8ce1);
    if(pixel(6,6)!=255 || glGetError())return 99;
    glDrawBuffer(0x8ce0);
    glClearColor(0,0,1,1);
    glClear(0x4000);
    if(pixel(6,6)!=255)return 100;
    glReadBuffer(0x8ce0);
    if(pixel(6,6)!=0xff0000 || glGetError())return 101;
    glUseProgram(0);
    glDeleteTextures(2,pair);
    glViewport(0,0,1280,720);
    puts("two color targets OK");
    glDeleteFramebuffers(1,&fb);
    if(glGetError())return 65;
    puts("render to texture OK");
    glDeleteBuffers(2,b);
    glDeleteVertexArrays(1,&vao);
    unsigned programs[36],stages[36];
    for(int i=0;i<36;i++){
        programs[i]=glCreateProgram();
        stages[i]=glCreateShader(0x8b30);
        if(!programs[i]||!stages[i]||!compile(stages[i],"out vec4 c;void main(){c=vec4(1.0);}"))return 252;
        glAttachShader(programs[i],vs);
        glAttachShader(programs[i],stages[i]);
        glLinkProgram(programs[i]);
        glDeleteShader(stages[i]);
    }
    for(int i=0;i<36;i++){
        glGetProgramiv(programs[i],0x8b82,&ok);
        if(!ok)return 253;
        glUseProgram(programs[i]);
        glDeleteProgram(programs[i]);
    }
    glUseProgram(0);
    if(glGetError())return 254;
    puts("36 cached shader programs and deferred deletion OK");
    glDetachShader(p,fs);
    glDeleteProgram(p);
    glDeleteShader(vs);
    glDeleteShader(fs);
    if(glGetError()) return 49;
    puts("programmable pixels OK");
    return 0;
}

int main(void) {
    if (quartz_gl_open(1280,720)) return 1;
    puts(glGetString(0x1f01));
    glActiveTexture(0x84c0);
    glClearColor(1,1,1,1);
    glClear(0x4000);
    glEnable(0xbe2);
    glBlendEquation(0x800b);
    glBlendFuncSeparate(1,1,0,1);
    glColor3f(1,0,0);
    glBegin(4);glVertex2f(-1,-1);glVertex2f(3,-1);glVertex2f(-1,3);glEnd();
    unsigned blended=0;
    glReadPixels(10,10,1,1,0x1908,0x1401,&blended);
    if(blended!=0xffffff00 || glGetError())return 139;
    glDisable(0xbe2);
    glBlendEquation(0x8006);
    glBlendFuncSeparate(1,0,1,0);
    glColor3f(1,1,1);
    puts("separate alpha and reverse subtract OK");
    glPointSize(6);
    glColor3f(1,0,0);
    glBegin(0);glVertex2f(0,0);glEnd();
    float size=0;
    glGetFloatv(0xb11,&size);
    if(size!=6 || pixel(641,361)!=255 || glGetError())return 140;
    glBindTexture(0xde1,99);
    unsigned pbo;
    glGenBuffers(1,&pbo);
    glBindBuffer(0x88eb,pbo);
    glPixelStorei(0xcf5,8);
    glCopyTexImage2D(0xde1,0,0x8058,640,360,3,2,0);
    glCopyTexSubImage2D(0xde1,0,0,0,10,10,1,1);
    glBindBuffer(0x88eb,0);
    glDeleteBuffers(1,&pbo);
    glPixelStorei(0xcf5,4);
    unsigned copy[6];
    glGetTexImage(0xde1,0,0x1908,0x1401,copy);
    if(copy[0]!=0xffffff00 || copy[5]!=0xff0000ff || glGetError())return 141;
    unsigned copied=99;
    glDeleteTextures(1,&copied);
    glColor3f(1,1,1);
    puts("point and framebuffer copies OK");
    int result=programmable(); if(result) return result;
    glClearColor(1,0,1,1);
    glClearDepth(.5);
    glClearStencil(42);
    glClear(0x4500);
    static unsigned char pixels[2][3840], table[256];
    glReadPixels(0,0,1280,2,0x1907,0x1401,pixels);
    if (pixels[0][0]!=255 || pixels[1][3839]!=255 || glGetError()) return 2;
    float depth=0;
    unsigned char stencil[4]={0};
    glReadPixels(2,1,1,1,0x1902,0x1406,&depth);
    glReadPixels(2,1,1,1,0x1901,0x1401,stencil);
    if (depth<.499 || depth>.501 || stencil[0]!=42 || glGetError()) return 3;
    puts("readback OK");
    int status=clip_test();
    if(status) return status;
    if((status=partial_clear()))return status;
    if((status=alignment()))return status;
    glEnable(0xde1);
    glBindTexture(0xde1,1);
    glTexParameteri(0xde1,0x2801,0x2700);
    for (int level=0; level<3; ++level) {
        unsigned data[16];
        for(int i=0;i<16;++i) data[i]=0xff000000u|(255u<<(8*level));
        glTexImage2D(0xde1,level,0x1908,4>>level,4>>level,0,0x1908,0x1401,data);
    }
    for(int i=0;i<256;i++) table[i]=255-i;
    quartz_gl_gamma(table,table,table);
    for (int level=0; level<3; ++level) {
        glBegin(4);
        glTexCoord2f(0,0); glVertex2f(-1,-1);
        glTexCoord2f(640<<level,0); glVertex2f(3,-1);
        glTexCoord2f(0,0); glVertex2f(-1,3);
        glEnd();
        if(quartz_gl_present()) return 4;
        unsigned color=0;
        glReadPixels(7,8,1,1,0x1908,0x1401,&color);
        printf("%x\n",color);
        if(color!=(0xff000000u|(255u<<(8*level))) || glGetError()) return 5;
    }
    if((status=environments())) return status;
    unsigned old;
    glGenBuffers(1,&old);
    glBindBuffer(0x8892,old);
    if(!glIsBuffer(old))return 212;
    quartz_gl_close();
    if(quartz_gl_open(1280,720))return 213;
    if(glIsBuffer(old) || glGetError())return 214;
    quartz_gl_close();
    puts("mip and pre-gamma pixels OK");
    return 0;
}
