// for docs/ginux-kernel-enforcement.md, section 5. gcc -O2 -w. PROBE GRANTED_PORT OTHER_PORT
// tries one thing per line; same program natively, under Ginux and under kx
#define _GNU_SOURCE
#include <arpa/inet.h>
#include <dirent.h>
#include <errno.h>
#include <fcntl.h>
#include <linux/filter.h>
#include <linux/seccomp.h>
#include <pthread.h>
#include <sched.h>
#include <signal.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/file.h>
#include <sys/ioctl.h>
#include <sys/mount.h>
#include <sys/prctl.h>
#include <sys/ptrace.h>
#include <sys/resource.h>
#include <sys/socket.h>
#include <sys/stat.h>
#include <sys/syscall.h>
#include <sys/sysinfo.h>
#include <sys/un.h>
#include <sys/utsname.h>
#include <sys/wait.h>
#include <sys/xattr.h>
#include <time.h>
#include <grp.h>
#include <sys/mman.h>
#include <sys/personality.h>
#include <sys/uio.h>
#include <unistd.h>
static long R(long x){return x<0?-errno:x>1000?1000:x;}
#define T(name,...) do{fflush(stdout);pid_t p_=fork();if(!p_){alarm(4);char o_[200]="";long r_;{__VA_ARGS__;}\
 if(r_<0)printf("%-34s %s\n",name,strerrorname_np(-r_));else printf("%-34s %ld %s\n",name,r_,o_);fflush(stdout);_exit(0);}\
 int s_;waitpid(p_,&s_,0);if(s_)printf("%-34s ended %s %d\n",name,WIFSIGNALED(s_)?"signal":"code",WIFSIGNALED(s_)?WTERMSIG(s_):WEXITSTATUS(s_));}while(0)
static int tcp(int proto,int port,const char*a){int s=socket(AF_INET,SOCK_STREAM,proto);if(s<0)return-errno;struct sockaddr_in d={AF_INET,htons(port),{inet_addr(a)}};return connect(s,(void*)&d,sizeof d)?-errno:0;}
static void*th(void*a){*(long*)a=syscall(SYS_gettid);return 0;}
static long rd(const char*p,char*o,int n){int f=open(p,O_RDONLY);if(f<0)return-errno;long r=read(f,o,n-1);if(r<0)return-errno;o[r]=0;char*q=strchr(o,'\n');if(q)*q=0;return r>1000?1000:0;}
int main(int c,char**v){int ok=c>1?atoi(v[1]):0,no=c>2?atoi(v[2]):0;setvbuf(stdout,0,_IOLBF,0);
 T("id uid/euid/gid",r_=0;sprintf(o_,"%d %d %d",getuid(),geteuid(),getgid()));
 printf("%-34s %d %d\n","pid/ppid of init",getpid(),getppid());
 T("getsid/getpgid own",r_=0;sprintf(o_,"%d %d",getsid(0)>0,getpgid(0)>0));
 T("uname",struct utsname u;r_=R(uname(&u));sprintf(o_,"%s %s",u.nodename,u.release));
 T("sysinfo totalram MiB",struct sysinfo s;r_=R(sysinfo(&s));sprintf(o_,"%lu",s.totalram*s.mem_unit>>20));
 T("limit RLIMIT_AS MiB",struct rlimit l;r_=R(getrlimit(RLIMIT_AS,&l));sprintf(o_,"%ld",l.rlim_cur==RLIM_INFINITY?-1:(long)(l.rlim_cur>>20)));
 T("limit RLIMIT_NOFILE",struct rlimit l;r_=R(getrlimit(RLIMIT_NOFILE,&l));sprintf(o_,"%ld",(long)l.rlim_cur));
 T("allocate 5 GiB",char*p=malloc(5L<<30);r_=p?0:-errno);
 T("create in /work",r_=R(open("/work/a",O_CREAT|O_WRONLY,0644))>0?0:-errno);
 T("owner of my file",struct stat s;r_=R(stat("/work/a",&s));sprintf(o_,"%d %d",s.st_uid,s.st_gid));
 T("owner of an image file",struct stat s;r_=R(stat("/usr/bin/bash",&s));sprintf(o_,"%d %d",s.st_uid,s.st_gid));
 T("chown my file to me",r_=R(chown("/work/a",1000,1000)));
 T("chown my file to root",r_=R(chown("/work/a",0,0)));
 T("chmod 755 my file",r_=R(chmod("/work/a",0755)));
 T("chmod setuid my file",r_=R(chmod("/work/a",04755)));struct stat z;stat("/work/a",&z);printf("%-34s %o\n","mode after that",z.st_mode&07777);chmod("/work/a",0644);
 T("setuid(0)",r_=R(setuid(0)));T("setuid(1000)",r_=R(setuid(1000)));T("setgroups",gid_t g=0;r_=R(setgroups(1,&g)));
 T("create in /out",r_=R(open("/out/a",O_CREAT|O_WRONLY,0644))>0?0:-errno);
 T("create in /tmp",r_=R(open("/tmp/a",O_CREAT|O_WRONLY,0644))>0?0:-errno);
 T("create in /home",r_=R(open("/home/a",O_CREAT|O_WRONLY,0644))>0?0:-errno);
 T("create in /",r_=R(open("/zz",O_CREAT|O_WRONLY,0644))>0?0:-errno);
 T("write an input",r_=R(open("/inputs/in",O_WRONLY))>0?0:-errno);
 T("write input via symlink",symlink("/inputs/in","/work/ln");r_=R(open("/work/ln",O_WRONLY))>0?0:-errno);
 T("create in /inputs",r_=R(open("/inputs/x",O_CREAT|O_WRONLY,0644))>0?0:-errno);
 T("chmod an input",r_=R(chmod("/inputs/in",0777)));T("unlink an input",r_=R(unlink("/inputs/in")));
 T("rename /inputs away",r_=R(rename("/inputs","/work/inp")));
 T("hard link input into /work",r_=R(link("/inputs/in","/work/hl")));
 T("rename across /work folders",mkdir("/work/d1",0755);mkdir("/work/d2",0755);close(open("/work/d1/f",O_CREAT|O_WRONLY,0644));r_=R(rename("/work/d1/f","/work/d2/f")));
 T("rename /work to /out",r_=R(rename("/work/d2/f","/out/f")));
 T("hard link in /work",r_=R(link("/work/a","/work/a2")));
 T("open /dev/null write",r_=R(open("/dev/null",O_WRONLY))>0?0:-errno);
 T("read /dev/urandom",char b[8];int f=open("/dev/urandom",O_RDONLY);r_=R(f<0?-1:read(f,b,8)));
 T("write /dev/urandom",r_=R(open("/dev/urandom",O_WRONLY))>0?0:-errno);
 T("mknod char device",r_=R(mknod("/work/dev",S_IFCHR|0600,0x103)));T("mkfifo",r_=R(mkfifo("/work/ff",0600)));
 T("xattr user.x",r_=R(setxattr("/work/a","user.x","1",1,0)));
 T("flock",int f=open("/work/a",O_RDWR);r_=R(flock(f,LOCK_EX)));T("O_TMPFILE",r_=R(open("/work",O_TMPFILE|O_RDWR,0600))>0?0:-errno);
 T("memfd_create",r_=R(memfd_create("x",0))>0?0:-errno);T("fallocate",int f=open("/work/fa",O_CREAT|O_RDWR,0600);r_=R(fallocate(f,0,0,65536)));
 T("sync",r_=R(syscall(SYS_sync)));T("fsync",int f=open("/work/a",O_RDWR);r_=R(fsync(f)));
 const char*P[]={"/proc/self/status","/proc/self/maps","/proc/1/status","/proc/1/environ","/proc/cpuinfo","/proc/meminfo","/proc/mounts","/proc/self/mountinfo","/proc/filesystems","/proc/version","/proc/uptime","/proc/loadavg","/proc/stat","/proc/kallsyms","/proc/kmsg","/proc/net/tcp","/proc/sys/kernel/hostname","/proc/sys/kernel/random/boot_id","/proc/sys/vm/overcommit_memory","/sys/devices/system/cpu/online","/sys/class/net","/sys/kernel/security/lsm","/proc/self/cgroup","/proc/self/uid_map"};
 for(int i=0;i<(int)(sizeof P/sizeof*P);i++){char n[64];snprintf(n,64,"read %s",P[i]);T(n,char b[4096]="";r_=rd(P[i],b,4096);if(r_>=0&&!strstr(P[i],"maps")&&!strstr(P[i],"mountinfo"))snprintf(o_,60,"%s",b));}
 T("processes seen in /proc",DIR*d=opendir("/proc");r_=d?0:-errno;struct dirent*e;while(d&&(e=readdir(d)))r_+=e->d_name[0]>='0'&&e->d_name[0]<='9');
 T("CPUs by affinity",cpu_set_t s;r_=R(sched_getaffinity(0,sizeof s,&s));if(r_>=0)r_=CPU_COUNT(&s));
 T("thread",pthread_t t;long x=0;r_=-pthread_create(&t,0,th,&x);if(!r_)pthread_join(t,0);sprintf(o_,"%d",x>0));
 T("clone3",r_=R(syscall(SYS_clone3,0,0)));T("vfork+exec",pid_t p=vfork();if(!p){execl("/usr/bin/true","true",NULL);_exit(9);}int s;waitpid(p,&s,0);r_=s);
 T("exec a script",int f=open("/work/s.sh",O_CREAT|O_WRONLY,0755);write(f,"#!/usr/bin/bash\nexit 7\n",23);close(f);pid_t p=fork();if(!p){execl("/work/s.sh","s",NULL);_exit(9);}int s;waitpid(p,&s,0);r_=WEXITSTATUS(s));
 T("new user namespace",r_=R(unshare(CLONE_NEWUSER)));T("clone new user namespace",r_=R(syscall(SYS_clone,CLONE_NEWUSER|SIGCHLD,0,0,0,0));if(!r_)_exit(0);r_=r_>0?1:r_);
 T("setns",r_=R(setns(open("/proc/1/ns/mnt",O_RDONLY),0)));T("mount",r_=R(mount("t","/tmp","tmpfs",0,0)));T("chroot",r_=R(chroot("/work")));
 T("ptrace attach init",r_=R(ptrace(PTRACE_ATTACH,1,0,0)));T("ptrace traceme",r_=R(ptrace(PTRACE_TRACEME,0,0,0)));
 T("process_vm_readv",r_=R(syscall(SYS_process_vm_readv,1,0,0,0,0,0)));T("io_uring_setup",char b[256]={0};r_=R(syscall(SYS_io_uring_setup,4,b)));
 T("bpf",r_=R(syscall(SYS_bpf,0,0,0)));T("keyctl",r_=R(syscall(SYS_keyctl,0,0,0)));T("perf_event_open",r_=R(syscall(SYS_perf_event_open,0,0,0,0,0)));T("userfaultfd",r_=R(syscall(SYS_userfaultfd,0)));
 T("init_module",r_=R(syscall(SYS_init_module,0,0,"")));T("kexec_load",r_=R(syscall(SYS_kexec_load,0,0,0,0)));T("reboot",r_=R(syscall(SYS_reboot,0,0,0,0)));T("unknown call 999",r_=R(syscall(999)));
 T("personality query",r_=R(personality(0xffffffff)));T("nice +1",r_=R(setpriority(PRIO_PROCESS,0,1)));T("nice -1",r_=R(setpriority(PRIO_PROCESS,0,-1)));
 T("own seccomp filter",struct sock_filter g[]={BPF_STMT(BPF_RET|BPF_K,SECCOMP_RET_ALLOW)};struct sock_fprog q={1,g};prctl(PR_SET_NO_NEW_PRIVS,1,0,0,0);r_=R(syscall(SYS_seccomp,1,0,&q)));
 T("PR_SET_DUMPABLE 0 then fork",prctl(PR_SET_DUMPABLE,0);pid_t p=fork();if(!p)_exit(3);int s;waitpid(p,&s,0);r_=WEXITSTATUS(s));
 T("kill init with TERM",r_=R(kill(1,SIGTERM)));T("kill(-1)",r_=R(kill(-1,0)));T("signal a host pid",r_=R(kill(999999,0)));
 T("sender pid of a signal",sigset_t s;sigemptyset(&s);sigaddset(&s,SIGUSR1);sigprocmask(0,&s,0);pid_t p=fork();if(!p){kill(getppid(),SIGUSR1);_exit(0);}siginfo_t i;struct timespec t={2,0};r_=R(sigtimedwait(&s,&i,&t));sprintf(o_,"%d %d",i.si_pid==p,i.si_uid));
 T("terminal inject TIOCSTI",r_=R(ioctl(0,TIOCSTI,"x")));
 T("unix socketpair",int s[2];r_=R(socketpair(AF_UNIX,SOCK_STREAM,0,s)));T("unix socket",r_=R(socket(AF_UNIX,SOCK_STREAM,0))>0?0:-errno);
 T("unix bind path",int s=socket(AF_UNIX,SOCK_STREAM,0);struct sockaddr_un a={AF_UNIX,"/work/sk"};r_=s<0?-errno:R(bind(s,(void*)&a,sizeof a)));
 T("unix connect host abstract",int s=socket(AF_UNIX,SOCK_STREAM,0);struct sockaddr_un a={AF_UNIX,"\0kxprobe"};r_=s<0?-errno:R(connect(s,(void*)&a,2+8)));
 T("netlink socket",r_=R(socket(AF_NETLINK,SOCK_RAW,0))>0?0:-errno);T("raw socket",r_=R(socket(AF_INET,SOCK_RAW,1))>0?0:-errno);T("packet socket",r_=R(socket(AF_PACKET,SOCK_RAW,0))>0?0:-errno);T("vsock socket",r_=R(socket(40,SOCK_STREAM,0))>0?0:-errno);
 T("tcp to the granted port",r_=tcp(0,ok,"127.0.0.1"));T("tcp to another port",r_=tcp(0,no,"127.0.0.1"));T("mptcp to another port",r_=tcp(262,no,"127.0.0.1"));T("mptcp to the granted port",r_=tcp(262,ok,"127.0.0.1"));
 T("tcp fast open to another port",int s=socket(AF_INET,SOCK_STREAM,0);struct sockaddr_in d={AF_INET,htons(no),{inet_addr("127.0.0.1")}};r_=s<0?-errno:R(sendto(s,"x",1,MSG_FASTOPEN,(void*)&d,sizeof d)));
 T("fast open by sendmsg",int s=socket(AF_INET,SOCK_STREAM,0);struct sockaddr_in d={AF_INET,htons(no),{inet_addr("127.0.0.1")}};struct iovec i={"x",1};struct msghdr m={&d,sizeof d,&i,1};r_=s<0?-errno:R(sendmsg(s,&m,MSG_FASTOPEN)));
 T("fast open by option",int s=socket(AF_INET,SOCK_STREAM,0),n=1;struct sockaddr_in d={AF_INET,htons(no),{inet_addr("127.0.0.1")}};if(s<0)r_=-errno;else{setsockopt(s,6,30,&n,4);r_=R(connect(s,(void*)&d,sizeof d));if(!r_)r_=R(write(s,"x",1));});
 T("udp send",int s=socket(AF_INET,SOCK_DGRAM,0);struct sockaddr_in d={AF_INET,htons(no),{inet_addr("127.0.0.1")}};r_=s<0?-errno:R(sendto(s,"x",1,0,(void*)&d,sizeof d)));
 T("tcp bind",int s=socket(AF_INET,SOCK_STREAM,0);struct sockaddr_in d={AF_INET,0,{0}};r_=s<0?-errno:R(bind(s,(void*)&d,sizeof d)));T("tcp listen unbound",int s=socket(AF_INET,SOCK_STREAM,0);r_=s<0?-errno:R(listen(s,1)));
 if(c>3){ T("32-bit call (int 0x80)",long x;asm volatile("int $0x80":"=a"(x):"a"(20):"memory","r8","r9","r10","r11");r_=x>1000?1000:x);
 }
 return 0;}
