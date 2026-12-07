/*
 * Linked into both static musl executables (Shairport Sync and NQPTP) so they
 * run on Android 8.1 unchanged.
 *
 * 1. shm_open()/shm_unlink(): Android has no /dev/shm, and an app could not
 *    reach it anyway. NQPTP (root) and Shairport Sync (the companion app's uid)
 *    share their clock through one small file instead. This definition takes
 *    the place of musl's, so neither source tree needs a patch. The directory
 *    comes from $NQPTP_SHM_DIR (default /dev/shm): "/nqptp" becomes
 *    "$NQPTP_SHM_DIR/nqptp".
 *
 * 2. Seccomp: Android kills an app process with SIGSYS on any syscall outside
 *    its allow-list, where Linux would return ENOSYS. Bionic only uses the
 *    "*at" family, so the list leaves out old calls musl still makes on 32-bit
 *    ARM (mknod for mkfifo, mkdir, unlink, stat64, poll…). A SIGSYS handler
 *    redoes those through their modern equivalent, and turns anything else
 *    into ENOSYS (logged once) so libc and OpenSSL take their usual fallbacks
 *    instead of the process dying.
 *
 * 3. Inherited descriptors are closed at start: NQPTP is launched through a
 *    root shell whose socket would otherwise stay open in it, keeping that
 *    shell session (and its caller) waiting forever.
 */
#define _GNU_SOURCE
#include <errno.h>
#include <fcntl.h>
#include <limits.h>
#include <signal.h>
#include <stdio.h>
#include <stdlib.h>
#include <stdint.h>
#include <string.h>
#include <poll.h>
#include <sys/select.h>
#include <sys/time.h>
#include <sys/mman.h>
#include <sys/syscall.h>
#include <time.h>
#include <ucontext.h>
#include <unistd.h>

static int shm_path(const char *name, char *out, size_t size) {
  const char *dir = getenv("NQPTP_SHM_DIR");
  if (dir == NULL || *dir == '\0')
    dir = "/dev/shm";
  while (*name == '/')
    name++;
  if (*name == '\0' || strchr(name, '/') != NULL) {
    errno = EINVAL;
    return -1;
  }
  if ((size_t)snprintf(out, size, "%s/%s", dir, name) >= size) {
    errno = ENAMETOOLONG;
    return -1;
  }
  return 0;
}

int shm_open(const char *name, int flag, mode_t mode) {
  char path[PATH_MAX];
  if (shm_path(name, path, sizeof(path)) != 0)
    return -1;
  return open(path, flag | O_NOFOLLOW | O_CLOEXEC, mode);
}

int shm_unlink(const char *name) {
  char path[PATH_MAX];
  if (shm_path(name, path, sizeof(path)) != 0)
    return -1;
  return unlink(path);
}

__attribute__((constructor)) static void close_inherited_fds(void) {
  for (int fd = 3; fd < 256; fd++)
    close(fd);
}

#if defined(__arm__)
/*
 * The hot ones are replaced outright, so they never trap (a SIGSYS round trip costs far more
 * than the call): musl implements poll, select and accept with the old ARM syscalls, but its
 * ppoll, pselect and accept4 use the allowed ones and are cancellation points just the same.
 */
#include <sys/socket.h>

int poll(struct pollfd *fds, nfds_t n, int timeout) {
  struct timespec ts = {timeout / 1000, (timeout % 1000) * 1000000L};
  return ppoll(fds, n, timeout >= 0 ? &ts : NULL, NULL);
}

int select(int n, fd_set *r, fd_set *w, fd_set *e, struct timeval *tv) {
  struct timespec ts;
  if (tv != NULL) {
    ts.tv_sec = tv->tv_sec;
    ts.tv_nsec = tv->tv_usec * 1000L;
  }
  return pselect(n, r, w, e, tv != NULL ? &ts : NULL, NULL);
}

int accept(int fd, struct sockaddr *restrict addr, socklen_t *restrict len) {
  // Not flags 0: musl's accept4 hands that straight back to accept().
  return accept4(fd, addr, len, SOCK_CLOEXEC);
}

static volatile unsigned char reported[512];

/* Old ARM EABI syscall numbers (no longer in the headers' names on every libc). */
enum {
  OLD_open = 5, OLD_creat = 8, OLD_link = 9, OLD_unlink = 10, OLD_mknod = 14, OLD_chmod = 15,
  OLD_access = 33, OLD_rename = 38, OLD_mkdir = 39, OLD_rmdir = 40, OLD_pipe = 42,
  OLD_dup2 = 63, OLD_symlink = 83, OLD_readlink = 85, OLD_poll = 168, OLD_chown32 = 212,
  OLD_lchown32 = 198, OLD_stat64 = 195, OLD_lstat64 = 196, OLD_epoll_create = 250,
  OLD_epoll_wait = 252, OLD_pause = 29, OLD_newselect = 142, OLD_accept = 285,
};

static long redo(long nr, unsigned long a, unsigned long b, unsigned long c, unsigned long d,
                 unsigned long e) {
  switch (nr) {
  case OLD_open:
    return syscall(SYS_openat, AT_FDCWD, a, b, c);
  case OLD_creat:
    return syscall(SYS_openat, AT_FDCWD, a, O_CREAT | O_WRONLY | O_TRUNC, b);
  case OLD_link:
    return syscall(SYS_linkat, AT_FDCWD, a, AT_FDCWD, b, 0);
  case OLD_unlink:
    return syscall(SYS_unlinkat, AT_FDCWD, a, 0);
  case OLD_mknod:
    return syscall(SYS_mknodat, AT_FDCWD, a, b, c);
  case OLD_chmod:
    return syscall(SYS_fchmodat, AT_FDCWD, a, b, 0);
  case OLD_access:
    return syscall(SYS_faccessat, AT_FDCWD, a, b, 0);
  case OLD_rename:
    return syscall(SYS_renameat, AT_FDCWD, a, AT_FDCWD, b);
  case OLD_mkdir:
    return syscall(SYS_mkdirat, AT_FDCWD, a, b);
  case OLD_rmdir:
    return syscall(SYS_unlinkat, AT_FDCWD, a, AT_REMOVEDIR);
  case OLD_pipe:
    return syscall(SYS_pipe2, a, 0);
  case OLD_dup2:
    if (a == b) // dup3 refuses equal fds; dup2 returns the fd if it is open
      return syscall(SYS_fcntl, a, F_GETFD) < 0 ? -1 : (long)b;
    return syscall(SYS_dup3, a, b, 0);
  case OLD_symlink:
    return syscall(SYS_symlinkat, a, AT_FDCWD, b);
  case OLD_readlink:
    return syscall(SYS_readlinkat, AT_FDCWD, a, b, c);
  case OLD_chown32:
    return syscall(SYS_fchownat, AT_FDCWD, a, b, c, 0);
  case OLD_lchown32:
    return syscall(SYS_fchownat, AT_FDCWD, a, b, c, AT_SYMLINK_NOFOLLOW);
  case OLD_stat64:
    return syscall(SYS_fstatat64, AT_FDCWD, a, b, 0);
  case OLD_lstat64:
    return syscall(SYS_fstatat64, AT_FDCWD, a, b, AT_SYMLINK_NOFOLLOW);
  case OLD_poll: {
    int ms = (int)c;
    struct timespec ts = {ms / 1000, (ms % 1000) * 1000000L};
    return syscall(SYS_ppoll, a, b, ms < 0 ? NULL : &ts, NULL, 8);
  }
  case OLD_epoll_create:
    return syscall(SYS_epoll_create1, 0);
  case OLD_epoll_wait:
    return syscall(SYS_epoll_pwait, a, b, c, d, NULL, 8);
  case OLD_accept:
    return syscall(SYS_accept4, a, b, c, 0);
  case OLD_pause:
    return syscall(SYS_ppoll, NULL, 0, NULL, NULL, 8);
  case OLD_newselect: {
    // select(n, r, w, x, timeval*) → pselect6(n, r, w, x, timespec*, NULL)
    struct timeval *tv = (struct timeval *)(uintptr_t)e;
    struct timespec ts;
    if (tv != NULL) {
      ts.tv_sec = tv->tv_sec;
      ts.tv_nsec = tv->tv_usec * 1000L;
    }
    return syscall(SYS_pselect6, a, b, c, d, tv == NULL ? NULL : &ts, NULL);
  }
  default:
    errno = ENOSYS;
    return -2; // not redone
  }
}

static void on_sigsys(int sig, siginfo_t *info, void *context) {
  (void)sig;
  ucontext_t *uc = (ucontext_t *)context;
  int nr = info->si_syscall;
  int saved = errno;
  // Every so often, say how often this happens: a hot trap is worth replacing like poll above.
  static volatile unsigned long traps;
  if (++traps % 5000 == 0) {
    char line[80];
    int n = snprintf(line, sizeof(line), "android_compat: %lu syscalls redone so far (last %d)\n",
                     traps, nr);
    if (n > 0)
      write(2, line, (size_t)n);
  }
  long r = redo(nr, uc->uc_mcontext.arm_r0, uc->uc_mcontext.arm_r1, uc->uc_mcontext.arm_r2,
                uc->uc_mcontext.arm_r3, uc->uc_mcontext.arm_r4);
  if (r != -2) {
    uc->uc_mcontext.arm_r0 = (unsigned long)(r == -1 ? -errno : r);
    errno = saved;
    return;
  }
  errno = saved;
  if (nr >= 0 && nr < (int)sizeof(reported) && !reported[nr]) {
    reported[nr] = 1;
    char line[64];
    int n = snprintf(line, sizeof(line), "android_compat: syscall %d blocked, ENOSYS\n", nr);
    if (n > 0)
      write(2, line, (size_t)n);
  }
  uc->uc_mcontext.arm_r0 = (unsigned long)-ENOSYS;
}

__attribute__((constructor)) static void install_sigsys_handler(void) {
  struct sigaction sa;
  memset(&sa, 0, sizeof(sa));
  sa.sa_sigaction = on_sigsys;
  sa.sa_flags = SA_SIGINFO | SA_NODEFER;
  sigaction(SIGSYS, &sa, NULL);
}
#endif
