// Prototype for docs/ginux-kernel-enforcement.md: measures and compares, never for real use. gcc -O2
// A kernel-enforced Ginux backend. kx ROOT "PORT,PORT"|"" MEM_MIB PROG ARGS...  (started as root of a user namespace)
#define _GNU_SOURCE
#include <sched.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <unistd.h>
#include <fcntl.h>
#include <errno.h>
#include <poll.h>
#include <signal.h>
#include <grp.h>
#include <stddef.h>
#include <sys/wait.h>
#include <sys/mount.h>
#include <sys/prctl.h>
#include <sys/socket.h>
#include <sys/resource.h>
#include <sys/syscall.h>
#include <sys/sysinfo.h>
#include <sys/uio.h>
#include <sys/ioctl.h>
#include <netinet/in.h>
#include <linux/landlock.h>
#include <linux/seccomp.h>
#include <linux/filter.h>
#include <linux/audit.h>
// from Ginux catalogue 1002 at e9589d66
static const int allow_calls[]={6,19,22,35,40,86,127,130,131,187,188,189,191,192,194,195,197,198,200,204,221,222,223,224,226,229,234,269,274,275,295,316,322,326,327,0,1,2,3,4,5,7,8,9,10,11,12,13,14,15,17,18,20,21,24,25,28,32,33,39,45,53,57,58,59,60,61,62,63,72,73,74,75,76,77,79,80,81,82,83,84,87,88,89,92,93,94,95,98,100,102,104,105,106,107,108,109,110,111,112,113,114,116,117,119,121,124,125,126,128,133,137,138,140,141,158,186,190,193,196,199,202,213,217,218,228,230,231,232,233,247,253,254,255,257,258,259,260,262,263,264,265,266,267,270,271,273,280,281,283,285,286,287,289,290,291,292,293,294,302,318,319,332,334,424,434,436,439,441};
static const int net_calls[]={42,47,48,51,52,54,55,299};
static const int known_calls[]={6,19,22,35,40,86,127,130,131,187,188,189,191,192,194,195,197,198,200,204,221,222,223,224,226,229,234,268,269,274,275,295,316,322,326,327,0,1,2,3,4,5,7,8,9,10,11,12,13,14,15,16,17,18,20,21,24,25,28,32,33,39,41,42,43,44,45,46,47,48,49,50,51,52,53,54,55,56,57,58,59,60,61,62,63,72,73,74,75,76,77,79,80,81,82,83,84,87,88,89,90,91,92,93,94,95,98,99,100,102,104,105,106,107,108,109,110,111,112,113,114,116,117,119,121,124,125,126,128,133,135,137,138,140,141,153,157,158,162,165,166,169,186,190,193,196,199,202,213,217,218,228,230,231,232,233,247,253,254,255,257,258,259,260,262,263,264,265,266,267,270,271,273,280,281,283,285,286,287,288,289,290,291,292,293,294,299,302,306,307,317,318,319,332,334,424,434,435,436,439,441,452};
static const char*names[512]={[6]="lstat",[19]="readv",[22]="pipe",[35]="nanosleep",[40]="sendfile",[86]="link",[127]="rt_sigpending",[130]="rt_sigsuspend",[131]="sigaltstack",[187]="readahead",[188]="setxattr",[189]="lsetxattr",[191]="getxattr",[192]="lgetxattr",[194]="listxattr",[195]="llistxattr",[197]="removexattr",[198]="lremovexattr",[200]="tkill",[204]="sched_getaffinity",[221]="fadvise64",[222]="timer_create",[223]="timer_settime",[224]="timer_gettime",[226]="timer_delete",[229]="clock_getres",[234]="tgkill",[268]="fchmodat",[269]="faccessat",[274]="get_robust_list",[275]="splice",[295]="preadv",[316]="renameat2",[322]="execveat",[326]="copy_file_range",[327]="preadv2",[0]="read",[1]="write",[2]="open",[3]="close",[4]="stat",[5]="fstat",[7]="poll",[8]="lseek",[9]="mmap",[10]="mprotect",[11]="munmap",[12]="brk",[13]="rt_sigaction",[14]="rt_sigprocmask",[15]="rt_sigreturn",[16]="ioctl",[17]="pread64",[18]="pwrite64",[20]="writev",[21]="access",[24]="sched_yield",[25]="mremap",[28]="madvise",[32]="dup",[33]="dup2",[39]="getpid",[41]="socket",[42]="connect",[43]="accept",[44]="sendto",[45]="recvfrom",[46]="sendmsg",[47]="recvmsg",[48]="shutdown",[49]="bind",[50]="listen",[51]="getsockname",[52]="getpeername",[53]="socketpair",[54]="setsockopt",[55]="getsockopt",[56]="clone",[57]="fork",[58]="vfork",[59]="execve",[60]="exit",[61]="wait4",[62]="kill",[63]="uname",[72]="fcntl",[73]="flock",[74]="fsync",[75]="fdatasync",[76]="truncate",[77]="ftruncate",[79]="getcwd",[80]="chdir",[81]="fchdir",[82]="rename",[83]="mkdir",[84]="rmdir",[87]="unlink",[88]="symlink",[89]="readlink",[90]="chmod",[91]="fchmod",[92]="chown",[93]="fchown",[94]="lchown",[95]="umask",[98]="getrusage",[99]="sysinfo",[100]="times",[102]="getuid",[104]="getgid",[105]="setuid",[106]="setgid",[107]="geteuid",[108]="getegid",[109]="setpgid",[110]="getppid",[111]="getpgrp",[112]="setsid",[113]="setreuid",[114]="setregid",[116]="setgroups",[117]="setresuid",[119]="setresgid",[121]="getpgid",[124]="getsid",[125]="capget",[126]="capset",[128]="rt_sigtimedwait",[133]="mknod",[135]="personality",[137]="statfs",[138]="fstatfs",[140]="getpriority",[141]="setpriority",[153]="vhangup",[157]="prctl",[158]="arch_prctl",[162]="sync",[165]="mount",[166]="umount2",[169]="reboot",[186]="gettid",[190]="fsetxattr",[193]="fgetxattr",[196]="flistxattr",[199]="fremovexattr",[202]="futex",[213]="epoll_create",[217]="getdents64",[218]="set_tid_address",[228]="clock_gettime",[230]="clock_nanosleep",[231]="exit_group",[232]="epoll_wait",[233]="epoll_ctl",[247]="waitid",[253]="inotify_init",[254]="inotify_add_watch",[255]="inotify_rm_watch",[257]="openat",[258]="mkdirat",[259]="mknodat",[260]="fchownat",[262]="newfstatat",[263]="unlinkat",[264]="renameat",[265]="linkat",[266]="symlinkat",[267]="readlinkat",[270]="pselect6",[271]="ppoll",[273]="set_robust_list",[280]="utimensat",[281]="epoll_pwait",[283]="timerfd_create",[285]="fallocate",[286]="timerfd_settime",[287]="timerfd_gettime",[288]="accept4",[289]="signalfd4",[290]="eventfd2",[291]="epoll_create1",[292]="dup3",[293]="pipe2",[294]="inotify_init1",[299]="recvmmsg",[302]="prlimit64",[306]="syncfs",[307]="sendmmsg",[317]="seccomp",[318]="getrandom",[319]="memfd_create",[332]="statx",[334]="rseq",[424]="pidfd_send_signal",[434]="pidfd_open",[435]="clone3",[436]="close_range",[439]="faccessat2",[441]="epoll_pwait2",[452]="fchmodat2"};
#define D(x) do{if((long)(x)<0){fprintf(stderr,"kx %s: %s\n",#x,strerror(errno));_exit(125);}}while(0)
#define N(a) (int)(sizeof a/sizeof*a)
static struct sock_filter f[1024];static int k;
#define S(c,v) (f[k++]=(struct sock_filter)BPF_STMT(c,v))
#define J(c,v,t,e) (f[k++]=(struct sock_filter)BPF_JUMP(BPF_JMP|c|BPF_K,v,t,e))
#define OK S(BPF_RET|BPF_K,SECCOMP_RET_ALLOW)
#define ASK S(BPF_RET|BPF_K,SECCOMP_RET_USER_NOTIF)
#define ERR(e) S(BPF_RET|BPF_K,SECCOMP_RET_ERRNO|(e))
#define ARG(i) S(BPF_LD|BPF_W|BPF_ABS,offsetof(struct seccomp_data,args[i]))
#define NR S(BPF_LD|BPF_W|BPF_ABS,0)
static int filter(int net){
 S(BPF_LD|BPF_W|BPF_ABS,4);J(BPF_JEQ,AUDIT_ARCH_X86_64,1,0);S(BPF_RET|BPF_K,SECCOMP_RET_KILL_PROCESS);NR;
 for(int i=0;i<N(allow_calls);i++){J(BPF_JEQ,allow_calls[i],0,1);OK;}
 if(net)for(int i=0;i<N(net_calls);i++){J(BPF_JEQ,net_calls[i],0,1);OK;}
 J(BPF_JEQ,SYS_clone3,0,1);ERR(ENOSYS);                         // libc falls back to clone, whose flags are visible
 J(BPF_JEQ,SYS_clone,0,4);ARG(0);J(BPF_JSET,0x7E020080,0,1);ASK;OK;  // namespace flags
 J(BPF_JEQ,SYS_ioctl,0,5);ARG(1);J(BPF_JEQ,0x5412,1,0);J(BPF_JEQ,0x541C,0,1);ASK;OK; // TIOCSTI, TIOCLINUX
 J(BPF_JEQ,SYS_prctl,0,4);ARG(0);J(BPF_JEQ,PR_SET_SECCOMP,0,1);ASK;OK;
 J(BPF_JEQ,SYS_personality,0,4);ARG(0);J(BPF_JEQ,0xffffffff,0,1);OK;ASK;
 J(BPF_JEQ,SYS_seccomp,0,4);ARG(1);J(BPF_JSET,SECCOMP_FILTER_FLAG_NEW_LISTENER,0,1);ASK;OK;
 int m1[]={SYS_chmod,SYS_fchmod},m2[]={SYS_fchmodat,452};                        // no setuid or setgid bits
 for(int i=0;i<2;i++){J(BPF_JEQ,m1[i],0,4);ARG(1);J(BPF_JSET,06000,0,1);ASK;OK;}
 for(int i=0;i<2;i++){J(BPF_JEQ,m2[i],0,4);ARG(2);J(BPF_JSET,06000,0,1);ASK;OK;}
 J(BPF_JEQ,SYS_socket,0,net?13:7);ARG(0);
 if(net){J(BPF_JEQ,AF_UNIX,0,1);OK;J(BPF_JEQ,AF_INET,1,0);J(BPF_JEQ,AF_INET6,0,7);ARG(1);S(BPF_ALU|BPF_AND|BPF_K,0xf);J(BPF_JEQ,SOCK_STREAM,0,4);ARG(2);J(BPF_JEQ,0,1,0);J(BPF_JEQ,IPPROTO_TCP,0,1);OK;ASK;}
 else{J(BPF_JEQ,AF_UNIX,0,1);OK;ASK;S(BPF_RET|BPF_K,0);S(BPF_RET|BPF_K,0);S(BPF_RET|BPF_K,0);}
 J(BPF_JEQ,SYS_sendto,0,4);ARG(3);J(BPF_JSET,MSG_FASTOPEN,0,1);ASK;OK;
 if(net){J(BPF_JEQ,SYS_sendmsg,0,4);ARG(2);J(BPF_JSET,MSG_FASTOPEN,0,1);ASK;OK;
  J(BPF_JEQ,SYS_sendmmsg,0,4);ARG(3);J(BPF_JSET,MSG_FASTOPEN,0,1);ASK;OK;}
 ASK;struct sock_fprog g={k,f};return syscall(SYS_seccomp,SECCOMP_SET_MODE_FILTER,SECCOMP_FILTER_FLAG_NEW_LISTENER,&g);}
static void put(int d,const char*s){D(write(d,s,strlen(s)));}
static void rule(int r,const char*p,unsigned long a){int o=open(p,O_PATH|O_CLOEXEC);if(o<0)return;struct landlock_path_beneath_attr b={.allowed_access=a,.parent_fd=o};D(syscall(SYS_landlock_add_rule,r,LANDLOCK_RULE_PATH_BENEATH,&b,0));close(o);}
int main(int c,char**v){
 const char*root=v[1];char*ports=strdup(v[2]);long mem=atol(v[3]);int net=*ports!=0,go[2],sk[2];
 D(pipe2(go,O_CLOEXEC));D(socketpair(AF_UNIX,SOCK_STREAM|SOCK_CLOEXEC,0,sk));
 D(unshare(CLONE_NEWPID|CLONE_NEWIPC|CLONE_NEWUTS|CLONE_NEWNS|CLONE_NEWCGROUP|(net?0:CLONE_NEWNET)));
 pid_t p=fork();D(p);
 if(!p){char x;prctl(PR_SET_PDEATHSIG,SIGKILL);
  D(sethostname("ginux",5));D(mount(0,"/",0,MS_REC|MS_PRIVATE,0));
  D(mount(root,root,0,MS_BIND|MS_REC,0));char b[4096];snprintf(b,sizeof b,"%s/proc",root);D(mount("proc",b,"proc",MS_NOSUID|MS_NODEV|MS_NOEXEC,"subset=pid"));
  D(chdir(root));D(syscall(SYS_pivot_root,".","."));D(umount2(".",MNT_DETACH));D(chdir("/"));setsid();
  D(setgroups(0,0));
  D(setresgid(65534,65534,65534));D(setresuid(65534,65534,65534));D(prctl(PR_SET_DUMPABLE,1,0,0,0));
  D(unshare(CLONE_NEWUSER));D(prctl(PR_SET_DUMPABLE,1,0,0,0));D(write(sk[0],"u",1));D(read(sk[0],&x,1));   // parent writes the id map: 1000 inside is 65534 outside
  prctl(PR_SET_PDEATHSIG,SIGKILL);
  D(prctl(PR_SET_NO_NEW_PRIVS,1,0,0,0));
  struct landlock_ruleset_attr a={.handled_access_fs=0xffff,.handled_access_net=3,.scoped=3};
  int r=syscall(SYS_landlock_create_ruleset,&a,sizeof a,0);D(r);unsigned long rd=LANDLOCK_ACCESS_FS_EXECUTE|LANDLOCK_ACCESS_FS_READ_FILE|LANDLOCK_ACCESS_FS_READ_DIR;
  rule(r,"/",rd);rule(r,"/work",0xffff);rule(r,"/out",0xffff);rule(r,"/tmp",0xffff&~0);rule(r,"/proc",rd|LANDLOCK_ACCESS_FS_WRITE_FILE);
  rule(r,"/dev/null",LANDLOCK_ACCESS_FS_READ_FILE|LANDLOCK_ACCESS_FS_WRITE_FILE|LANDLOCK_ACCESS_FS_TRUNCATE);
  for(char*q=strtok(ports,",");q;q=strtok(0,",")){struct landlock_net_port_attr n={LANDLOCK_ACCESS_NET_CONNECT_TCP,atoi(q)};D(syscall(SYS_landlock_add_rule,r,LANDLOCK_RULE_NET_PORT,&n,0));}
  D(syscall(SYS_landlock_restrict_self,r,0));close(r);
  struct rlimit l={mem<<20,mem<<20};if(mem)D(setrlimit(RLIMIT_AS,&l));
  int o=getenv("NOFILTER")?-2:filter(net);if(o!=-2){D(o);
   // the filter is on now: hand the listener over with a call it allows (no sendmsg offline), so the parent takes it by pidfd
   char m[16];snprintf(m,16,"%d ",o);D(write(sk[0],m,strlen(m)));D(read(sk[0],&x,1));close(o);}
  char*e[]={"PATH=/usr/bin:/usr/sbin","TMPDIR=/work/tmp","HOME=/work","LC_ALL=C",0};execve(v[4],v+4,e);perror("exec");_exit(126);}
 char x,b[64];close(sk[0]);snprintf(b,64,"/proc/%d",p);int pd=open(b,O_PATH|O_DIRECTORY);D(pd);D(read(sk[1],&x,1));
 int d=openat(pd,"uid_map",O_WRONLY);D(d);put(d,"1000 65534 1\n");close(d);d=openat(pd,"setgroups",O_WRONLY);D(d);put(d,"deny");close(d);d=openat(pd,"gid_map",O_WRONLY);D(d);put(d,"1000 65534 1\n");close(d);
 D(write(sk[1],"g",1));int L=-1;long asked=0,denied=0;
 if(!getenv("NOFILTER")){memset(b,0,64);if(read(sk[1],b,16)>0){int pf=syscall(SYS_pidfd_open,p,0);D(pf);L=syscall(SYS_pidfd_getfd,pf,atoi(b),0);D(L);D(write(sk[1],"g",1));}}
 int pf=syscall(SYS_pidfd_open,p,0);struct pollfd q[2]={{L,POLLIN},{pf,POLLIN}};
 while(L>=0){if(poll(q,2,-1)<0)continue;if(q[1].revents)break;if(q[0].revents&(POLLHUP|POLLERR))break;if(!(q[0].revents&POLLIN))continue;
  struct seccomp_notif n={0};struct seccomp_notif_resp r={0};if(ioctl(L,SECCOMP_IOCTL_NOTIF_RECV,&n))continue;r.id=n.id;asked++;
  if(n.data.nr==SYS_sysinfo){struct sysinfo s={0};s.totalram=(mem?mem:4096)<<20;s.freeram=s.totalram;s.mem_unit=1;s.procs=1;struct iovec li={&s,sizeof s},ri={(void*)n.data.args[0],sizeof s};
   if(!ioctl(L,SECCOMP_IOCTL_NOTIF_ID_VALID,&n.id)&&process_vm_writev(n.pid,&li,1,&ri,1,0)!=sizeof s)r.error=-EFAULT;}
  else{int known=0;for(int i=0;i<N(known_calls);i++)known|=known_calls[i]==n.data.nr;r.error=known?-EPERM:-ENOSYS;denied++;
   if(denied<=8192)fprintf(stderr,"GINUX_KERNEL_AUDIT: sequence=%ld operation=syscall.%s syscall=%d action=deny result=%d\n",denied,n.data.nr<512&&names[n.data.nr]?names[n.data.nr]:"unknown",n.data.nr,r.error);}
  ioctl(L,SECCOMP_IOCTL_NOTIF_SEND,&r);}
 int s;waitpid(p,&s,0);if(getenv("KXSTAT"))fprintf(stderr,"asked=%ld denied=%ld filter=%d\n",asked,denied,k);
 return WIFEXITED(s)?WEXITSTATUS(s):128+WTERMSIG(s);}
