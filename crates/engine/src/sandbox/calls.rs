//! Wall 2, seccomp: the requests that Linux refuses to a program. They cover
//! what wall 1 does not see, above all connections.

use std::collections::BTreeMap;
use std::error::Error;

use nix::libc;
use seccompiler::SeccompCmpArgLen::{Dword, Qword};
use seccompiler::{
    BackendError, BpfProgram, SeccompAction, SeccompCmpOp as Op, SeccompCondition as If,
    SeccompFilter, SeccompRule, TargetArch, sock_filter,
};

/// Always refused.
const REFUSED: &[libc::c_long] = &[
    // Other programs and their memory.
    libc::SYS_ptrace,
    libc::SYS_process_vm_readv,
    libc::SYS_process_vm_writev,
    libc::SYS_pidfd_getfd,
    libc::SYS_kcmp,
    // Passwords that Linux keeps for the user.
    libc::SYS_keyctl,
    libc::SYS_add_key,
    libc::SYS_request_key,
    // Old ways to share memory and messages between any two programs.
    libc::SYS_shmget,
    libc::SYS_shmat,
    libc::SYS_shmctl,
    libc::SYS_semget,
    libc::SYS_semctl,
    libc::SYS_semop,
    libc::SYS_semtimedop,
    libc::SYS_msgget,
    libc::SYS_msgsnd,
    libc::SYS_msgrcv,
    libc::SYS_msgctl,
    libc::SYS_mq_open,
    libc::SYS_mq_unlink,
    // Leaving the group of programs that Cakrawala stops when the step ends.
    libc::SYS_setsid,
    libc::SYS_setpgid,
    // Another view of the files, in which wall 1 could be avoided.
    libc::SYS_unshare,
    libc::SYS_setns,
    libc::SYS_mount,
    libc::SYS_umount2,
    libc::SYS_pivot_root,
    libc::SYS_chroot,
    libc::SYS_open_tree,
    // `open_tree_attr`, which is too new to have a name here. Its number is the same
    // on every processor.
    467,
    libc::SYS_move_mount,
    libc::SYS_fsopen,
    libc::SYS_fsconfig,
    libc::SYS_fsmount,
    libc::SYS_fspick,
    libc::SYS_mount_setattr,
    libc::SYS_open_by_handle_at,
    // Parts of the kernel that data science does not need and attacks like.
    libc::SYS_bpf,
    libc::SYS_perf_event_open,
    libc::SYS_userfaultfd,
    // Hearing about every file that somebody opens.
    libc::SYS_fanotify_init,
    // Only root can do these, but Cakrawala can be started by root.
    libc::SYS_init_module,
    libc::SYS_finit_module,
    libc::SYS_delete_module,
    libc::SYS_kexec_load,
    libc::SYS_kexec_file_load,
    libc::SYS_reboot,
    libc::SYS_swapon,
    libc::SYS_swapoff,
];

/// These "do not exist", so that programs use an older way, which the rules can
/// see. `io_uring` can open a socket without asking for one, and `openat2` keeps what it
/// asks for in memory.
const ABSENT: &[libc::c_long] = &[
    libc::SYS_clone3,
    libc::SYS_openat2,
    libc::SYS_io_uring_setup,
    libc::SYS_io_uring_enter,
    libc::SYS_io_uring_register,
];

/// Notes on a file and its special marks, which wall 1 does not cover. Programs
/// that copy files know disks without them, so this is what they are told.
const MARKS: &[libc::c_long] = &[
    libc::SYS_setxattr,
    libc::SYS_lsetxattr,
    libc::SYS_fsetxattr,
    libc::SYS_removexattr,
    libc::SYS_lremovexattr,
    libc::SYS_fremovexattr,
    // `setxattrat`, `removexattrat` and `file_setattr`, which are too new to have
    // a name here. Their numbers are the same on every processor.
    463,
    466,
    469,
];

/// Hearing what happens in a folder, also in one that the program cannot open.
#[cfg(target_arch = "x86_64")]
const WATCHING: &[libc::c_long] = &[libc::SYS_inotify_init, libc::SYS_inotify_init1];
#[cfg(not(target_arch = "x86_64"))]
const WATCHING: &[libc::c_long] = &[libc::SYS_inotify_init1];

/// New namespaces give a program powers to attack the kernel with.
const NAMESPACES: &[libc::c_int] = &[
    libc::CLONE_NEWUSER,
    libc::CLONE_NEWNS,
    libc::CLONE_NEWNET,
    libc::CLONE_NEWPID,
    libc::CLONE_NEWIPC,
    libc::CLONE_NEWUTS,
    libc::CLONE_NEWCGROUP,
];

/// From now on for this process and everything it becomes or starts. Unix sockets
/// are how programs on one computer talk. They may only be allowed if nobody
/// outside can be reached with them, and `watching` only if the program sees none
/// but its own files. With `few_processors`, it keeps those that it has.
pub(super) fn limit(
    network: bool,
    unix_sockets: bool,
    watching: bool,
    few_processors: bool,
) -> Result<(), Box<dyn Error>> {
    refuse_second_numbers()?;
    apply(always(ABSENT), libc::ENOSYS)?;
    apply(always(MARKS), libc::EOPNOTSUPP)?;
    let mut refused = refused(network, unix_sockets)?;
    if few_processors {
        // It would take back the processors that the wallet cannot pay for.
        refused.extend(always(&[libc::SYS_sched_setaffinity]));
    }
    if !watching {
        refused.extend(always(WATCHING));
    }
    apply(refused, libc::EPERM)
}

type Rules = BTreeMap<libc::c_long, Vec<SeccompRule>>;

fn always(calls: &[libc::c_long]) -> Rules {
    calls.iter().map(|call| (*call, Vec::new())).collect()
}

/// A call is refused if one of its rules fits, or if it has none.
fn refused(network: bool, unix_sockets: bool) -> Result<Rules, Box<dyn Error>> {
    let mut rules = always(REFUSED);
    let is = |argument, op, value: libc::c_int| {
        If::new(argument, Dword, op, u64::from(value.cast_unsigned()))
    };

    let mut families = Vec::new();
    if network {
        families.extend([libc::AF_INET, libc::AF_INET6, libc::AF_NETLINK]);
    }
    if unix_sockets {
        families.push(libc::AF_UNIX);
    }
    let others: Vec<If> = families
        .iter()
        .map(|family| is(0, Op::Ne, *family))
        .collect::<Result<_, _>>()?;
    let sockets = match others.is_empty() {
        true => Vec::new(),
        false => vec![SeccompRule::new(others)?],
    };
    rules.insert(libc::SYS_socket, sockets);

    // Two ends that are connected to each other, which programs use inside
    // themselves. The datagram kind can still be pointed at somebody else.
    let mut pairs = vec![is(0, Op::Ne, libc::AF_UNIX)];
    if !unix_sockets {
        pairs.push(is(1, Op::MaskedEq(0xf), libc::SOCK_DGRAM));
        pairs.push(is(1, Op::MaskedEq(0xf), libc::SOCK_RAW));
    }
    rules.insert(libc::SYS_socketpair, any_of(pairs)?);

    let namespaces = NAMESPACES.iter().map(|kind| {
        let bit = u64::from(kind.cast_unsigned());
        If::new(0, Dword, Op::MaskedEq(bit), bit)
    });
    rules.insert(libc::SYS_clone, any_of(namespaces)?);

    // Typing into the terminal, as if the user did it.
    let typing = [libc::TIOCSTI, libc::TIOCLINUX].map(|request| If::new(1, Dword, Op::Eq, request));
    rules.insert(libc::SYS_ioctl, any_of(typing)?);

    // New limits for another program, for example for its time on the processor.
    let limits = vec![If::new(0, Dword, Op::Ne, 0)?, If::new(2, Qword, Op::Ne, 0)?];
    rules.insert(libc::SYS_prlimit64, vec![SeccompRule::new(limits)?]);
    rules.extend(unreadable()?);
    Ok(rules)
}

/// Making a file that its owner can start but not read. Linux does not count for us what such
/// a program works, see `counter`, and nobody else needs one.
fn unreadable() -> Result<Rules, BackendError> {
    let (start, read) = (0o100, 0o400);
    let mode = |argument| If::new(argument, Dword, Op::MaskedEq(start | read), start);
    let mut rules = Rules::new();
    let mut refuse = |call, conditions: Vec<If>| -> Result<(), BackendError> {
        let rule = SeccompRule::new(conditions)?;
        rules.entry(call).or_default().push(rule);
        Ok(())
    };
    refuse(libc::SYS_fchmod, vec![mode(1)?])?;
    refuse(libc::SYS_fchmodat, vec![mode(2)?])?;
    // `fchmodat2`, which is too new to have a name here.
    refuse(452, vec![mode(2)?])?;
    refuse(libc::SYS_mknodat, vec![mode(2)?])?;
    // What this takes away is missing in each new file.
    refuse(
        libc::SYS_umask,
        vec![If::new(0, Dword, Op::MaskedEq(start | read), read)?],
    )?;
    // Otherwise there is no mode, and anything can be in its place.
    for makes in [libc::O_CREAT, libc::O_TMPFILE & !libc::O_DIRECTORY] {
        let bit = u64::from(makes.cast_unsigned());
        let makes = |argument| If::new(argument, Dword, Op::MaskedEq(bit), bit);
        refuse(libc::SYS_openat, vec![makes(2)?, mode(3)?])?;
        #[cfg(target_arch = "x86_64")]
        refuse(libc::SYS_open, vec![makes(1)?, mode(2)?])?;
    }
    #[cfg(target_arch = "x86_64")]
    for call in [libc::SYS_chmod, libc::SYS_creat, libc::SYS_mknod] {
        refuse(call, vec![mode(1)?])?;
    }
    Ok(rules)
}

fn any_of(
    conditions: impl IntoIterator<Item = Result<If, BackendError>>,
) -> Result<Vec<SeccompRule>, BackendError> {
    let rules = conditions.into_iter();
    rules
        .map(|condition| SeccompRule::new(vec![condition?]))
        .collect()
}

fn apply(rules: Rules, answer: libc::c_int) -> Result<(), Box<dyn Error>> {
    let filter = SeccompFilter::new(
        rules,
        SeccompAction::Allow,
        SeccompAction::Errno(answer.cast_unsigned()),
        TargetArch::try_from(std::env::consts::ARCH)?,
    )?;
    let program: BpfProgram = filter.try_into()?;
    Ok(seccompiler::apply_filter(&program)?)
}

/// On x86-64 every request also exists under a second number, the "x32" one.
/// `seccompiler` does not look at those, so without this all of them were open.
fn refuse_second_numbers() -> Result<(), Box<dyn Error>> {
    if cfg!(target_arch = "x86_64") {
        let step = |code, jt, jf, k| sock_filter { code, jt, jf, k };
        let program: BpfProgram = vec![
            // Load the number. Is it one of those? Then it does not exist.
            step(0x20, 0, 0, 0),
            step(0x35, 0, 1, 0x4000_0000),
            step(0x06, 0, 0, 0x0005_0000 | libc::ENOSYS.cast_unsigned()),
            // Otherwise the other rules decide.
            step(0x06, 0, 0, 0x7fff_0000),
        ];
        seccompiler::apply_filter(&program)?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Whoever is not root cannot try these, so nothing else would notice that one
    /// is missing.
    #[test]
    fn every_way_to_start_another_kernel_is_refused() {
        for call in [
            libc::SYS_kexec_load,
            libc::SYS_kexec_file_load,
            libc::SYS_reboot,
        ] {
            let rules = refused(true, true).expect("rules");
            assert_eq!(rules.get(&call).map(Vec::len), Some(0), "{call}");
        }
    }
}
