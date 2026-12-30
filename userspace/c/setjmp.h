#pragma once
// x86-64 System V callee-saved registers, caller stack and return address.
typedef unsigned long jmp_buf[8];
int setjmp(jmp_buf) __attribute__((returns_twice));
_Noreturn void longjmp(jmp_buf, int);
