use crate::log;
use anyhow::{anyhow, Result};
use libseccomp::{ScmpAction, ScmpArgCompare, ScmpCompareOp, ScmpFilterContext, ScmpSyscall};

pub fn harden() -> Result<()> {
    // lock all current+future pages so secrets loaded after harden() never hit swap
    unsafe {
        if libc::mlockall(libc::MCL_CURRENT | libc::MCL_FUTURE) != 0 {
            log::log("sys", "mlockall unavailable (raise RLIMIT_MEMLOCK)");
        }
    }
    // seccomp: enforce W^X (no writable+executable pages) + deny dangerous syscalls (fail closed)
    let res = (|| -> Result<(), Box<dyn std::error::Error>> {
        let mut ctx = ScmpFilterContext::new(ScmpAction::Allow)?;
        let wx = (libc::PROT_WRITE | libc::PROT_EXEC) as u64;
        for name in ["mprotect", "mmap"] {
            let cmp = ScmpArgCompare::new(2, ScmpCompareOp::MaskedEqual(wx), wx);
            ctx.add_rule_conditional(ScmpAction::Errno(libc::EPERM), ScmpSyscall::from_name(name)?, &[cmp])?;
        }
        for name in ["ptrace", "process_vm_readv", "process_vm_writev", "bpf",
                     "kexec_load", "kexec_file_load", "mount", "umount2", "pivot_root",
                     "swapon", "swapoff", "init_module", "finit_module", "delete_module"] {
            ctx.add_rule(ScmpAction::Errno(libc::EPERM), ScmpSyscall::from_name(name)?)?;
        }
        ctx.load()?;
        Ok(())
    })();
    match res {
        Ok(_) => {
            log::log("sys", "seccomp: W^X + denylist active");
            Ok(())
        }
        Err(e) => {
            let msg = format!("seccomp failed: {e}");
            log::log("fail", &msg);
            Err(anyhow!(msg))
        }
    }
}
