# AGENTS.md

Repository guidance for coding agents. This is a learning RISC-V OS; use the current source as the authority when older notes describe a different implementation.

## Build & Run

Run commands from the repository root. The workspace contains the kernel (`my_os`) and the user library and programs (`user/`, package `user_lib`). There is no Makefile.

```bash
# Build user programs first: the kernel embeds their release artifacts.
cargo build -p user_lib --release

# Build and run the debug kernel.
cargo build
timeout 15 cargo run

# LOG is read at kernel compile time (default: TRACE).
LOG=INFO timeout 15 cargo run
```

The normal boot ends at an interactive `rCore shell` prompt (`>> `); it does not automatically execute every embedded app or shut down. A timeout while waiting for shell input is expected.

The current `.cargo/config.toml` runner hardcodes `target/riscv64gc-unknown-none-elf/debug/my_os` after `-kernel`. Cargo also appends the executable path, so QEMU receives an extra positional argument. For release kernels, or to avoid that extra argument, invoke QEMU directly:

```bash
cargo build --release
timeout 15 qemu-system-riscv64 -machine virt -nographic -bios default \
  -kernel target/riscv64gc-unknown-none-elf/release/my_os
```

Do not use `cargo run --release` to verify the release image while the runner still points at the debug image. Keep the root `.cargo/config.toml` free of shared linker `rustflags`: each package supplies its own linker script through its build script.

### Toolchain

- Rust nightly is required by the user library's `#![feature(linkage)]`. There is no pinned `rust-toolchain.toml`.
- Install the `riscv64gc-unknown-none-elf` target for the active toolchain.
- `rust-objcopy` must be on `PATH` (provided by `cargo-binutils`, with the matching `llvm-tools` component).
- Runtime tools: `qemu-system-riscv64`; debugging: `gdb-multiarch`, `rust-nm`, `rust-objdump`, and `rust-readobj`.

### Build Flow & Invalidation

The kernel's `build.rs` scans `target/riscv64gc-unknown-none-elf/release/` for regular files without an extension, excluding hidden files and the kernel itself. It converts each user ELF to a raw `.bin` with `rust-objcopy`, then generates `src/link_app.rs` with `NUM_APPS`, `APPS`, and `APP_NAMES`.

- `.bss` is explicitly marked `alloc,load,contents` during conversion so the binary covers the user heap and other BSS storage. Preserve this when changing app embedding.
- `src/link_app.rs` is generated and gitignored. Change `build.rs` or user sources instead of editing it.
- Discovery uses filesystem iteration order, not a stable app order. Apps are looked up by name; do not depend on their indices.
- All matching release artifacts are embedded, including stale binaries whose sources have been removed.
- With no user binaries, the script can generate empty app tables, but boot still requires an embedded `initproc` and will panic without it.

Each package passes `-T${CARGO_MANIFEST_DIR}/linker.ld` through its own build script. `user/build.rs` explicitly tracks `user/linker.ld`; the kernel build script currently tracks discovered user ELFs, but does **not** explicitly track the root `linker.ld` or release directory membership.

After user source or linker changes, rebuild `user_lib --release` before building the kernel. After changing the root linker script or adding/removing an app, force the kernel build script to rerun (for example, `touch build.rs`) and rebuild the kernel. Remove obsolete user ELF artifacts when an app is deleted or renamed; rerunning discovery alone does not remove them.

## Current Architecture

The kernel is Rust 2024, `#![no_std]` and `#![no_main]`, running in supervisor mode on OpenSBI. Sv39 paging isolates each user process. The current design supports dynamic processes, `fork`/`exec`/`waitpid`, a shell, and per-process file descriptors; it is no longer the fixed array of boot-time apps described in older notes.

Module roots are `src/mm.rs`, `src/task.rs`, `src/trap.rs`, `src/syscall.rs`, and `src/fs.rs`, with supporting files in the corresponding directories. Do not refer to nonexistent `mod.rs` files.

### Boot Flow

1. `src/entry.S::_start` sets up the 64KiB boot stack, initializes `sscratch`, clears BSS, and calls `kernel_main`.
2. `src/main.rs` initializes logging, lists embedded app names, initializes the 32MiB kernel heap and physical frame allocator, and activates `KERNEL_SPACE`.
3. Trap initialization sets `stvec = TRAMPOLINE`; timer initialization enables supervisor timer interrupts and arms the first tick.
4. `task::add_initproc()` creates/enqueues `INIT` from the embedded binary named `initproc`; `task::run_tasks()` enters the scheduler.
5. `user/src/bin/initproc.rs` forks and the child executes `shell`. Init waits for exited children and adopts/reaps orphaned processes.

## Memory Management

### Address Layout

| Region | Address / range | Notes |
| --- | --- | --- |
| Kernel image | Starts at `0x80200000` | Identity-mapped; section permissions follow the linker layout |
| Frame allocator | Page-aligned `ekernel..0x88000000` | Upper bound is `MEMORY_END` |
| Reserved user low addresses | `0..0x10000` | Unmapped, including NULL |
| User binary | Starts at `USER_BASE_VA = 0x10000` | Raw binary mapped R/W/X/U, not ELF segment permissions |
| User stack | `TRAP_CONTEXT - USER_STACK_SIZE..TRAP_CONTEXT` | 4KiB, R/W/U |
| Trap context | `TRAP_CONTEXT = TRAMPOLINE - PAGE_SIZE` | Per-process frame, R/W, no U bit |
| Trampoline | `TRAMPOLINE = 0xFFFFFFFFFFFFF000` | Shared R/X page, no U bit |

Constants live in `src/config.rs`. Assembly and linker scripts contain related literals; check them together when changing the layout. The linker declares a 128MiB region from the kernel base, while physical allocation is bounded independently by `MEMORY_END`.

Kernel stacks are allocated dynamically by `src/task/pid.rs::KernelStack`, not from the commented-out array in `loader.rs`. For a PID, the stack top is `TRAP_CONTEXT - pid * (KERNEL_STACK_SIZE + PAGE_SIZE)`; an 8KiB framed stack grows down from there, with a 4KiB guard gap between stacks. These mappings exist in the kernel address space. `KernelStack::drop` unmaps the stack and releases its data frames.

### Memory Modules

- `address.rs`: typed `PhyAddr`, `VirtAddr`, `PhyPageNum`, and `VirtPageNum`, conversions, page offsets, and Sv39 indices. Page numbers are not byte addresses: use `PhyAddr(addr).floor()` or typed conversions, not `PhyPageNum(addr)`.
- `frame_allocator.rs`: `StackFrameAllocator` and RAII `FrameTracker`; frames are zeroed on allocation and recycled on drop.
- `page_table.rs`: three-level `PageTable`, mapping/unmapping, address translation, and user-pointer translation helpers. Owning tables retain page-table frames in `frames`; `PageTable::from_token` is a non-owning view with an empty frame list.
- `memory_set.rs`: `MapArea` owns data frames; `MemorySet` owns the page table and areas. `from_bin` maps/copies a raw user binary, `from_parent` deeply copies mapped areas for `fork`, and `new_kernel` builds the identity mappings and trampoline.
- `user_buffer.rs`: `UserBuffer` holds translated, potentially noncontiguous page slices for file I/O.
- `heap_allocator.rs`: a 32MiB buddy heap in kernel BSS. The user library has a separate 4KiB buddy heap in `user/src/heap.rs`.

`remap_trap_context(ppn)` replaces the kernel's `TRAP_CONTEXT` mapping with the selected process's trap frame and executes `sfence.vma`. The scheduler calls it before switching to a task; `exec` calls it when installing a replacement address space.

Preserve ownership while frames are referenced. A running process's `MemorySet` must remain alive, but `exec` intentionally replaces it and exit intentionally releases its data pages. `recycle_data_pages()` currently clears owned areas without removing their PTEs; it is only used for an exiting address space that must never resume.

### User Pointers

The kernel page table does not map user code/data addresses. Translate user pointers with the process's page-table token before accessing them:

- `buffer_from_path(token, ptr, len)` translates a byte range into per-page slices.
- `str_from_path(token, addr)` reads a NUL-terminated string, used by `exec`.
- `refmut_from_path<T>(token, ptr)` translates a typed pointer, currently used for the `waitpid` exit code.

These helpers currently unwrap missing mappings, do not check U/R/W permissions, and the typed helper does not handle a value crossing a page boundary. Treat them as implementation limitations, not complete pointer validation. When changing syscall buffer handling, account for page boundaries, access permissions, alignment, and address arithmetic.

## Processes & Scheduling

- `task/control_block.rs`: `TaskControlBlock` owns a `PidHandle`, a dynamic `KernelStack`, and an inner `SyncRefCell`. The inner state contains the task context, address space/token, trap-frame PPN, parent/children, exit code, status, and file descriptor table.
- `task/manager.rs`: `TASK_MANAGER` holds a FIFO `VecDeque<Arc<TaskControlBlock>>` of ready tasks.
- `task/processor.rs`: `PROCESSOR` holds the current task and idle scheduler context. `run_tasks()` fetches a ready task, marks it Running, remaps its trap context, and switches from idle to task. An empty ready queue shuts down via SBI.
- `task/pid.rs`: PID allocation/recycling and kernel-stack ownership. PIDs start at zero; init is created first. `MAX_NUM_APP` is a leftover constant, not the ready-queue capacity.
- `task/init.rs`: lazy `INIT`, loaded by name, and `add_initproc()`.

The runnable state flow is `Ready → Running → Ready` on yield/preemption, or `Running → Zombie` on exit. Suspending takes the current task out of `PROCESSOR`, queues it as Ready, and switches to idle. Exiting releases data pages and descriptors, reparents children to init, and switches away permanently. The zombie's TCB, PID, and kernel stack remain until its parent reaps it.

`fork` deeply copies the parent's user memory, including its trap frame; it is not copy-on-write. It sets the child's return register (`a0`) to zero, updates the child's kernel stack and user `satp`, links parent/child, and queues the child. The parent receives the child's PID.

`exec` finds an embedded app by name, creates a fresh address space/trap frame, remaps `TRAP_CONTEXT`, and replaces the process memory. PID, kernel stack, parent/children, and file descriptors are preserved. There is no argument-vector support.

`waitpid` returns `-1` for no matching child, `-2` while a matching child is alive, and the reaped PID on success after writing its exit code. PID `-1` matches any child. User-space `wait`/`waitpid` retry with `yield_()` for `-2`; the kernel does not maintain a blocked wait queue. Reaping asserts that the parent's child list holds the only remaining strong reference to the zombie.

## Traps, Context Switching & Timer

- `src/trap/trap.S` is linked into the shared trampoline. On user trap, `csrrw sp, sscratch, sp` selects `TRAP_CONTEXT`; registers and `sstatus`/`sepc` are saved. The kernel `satp`, stack, and handler are read before changing address spaces.
- `src/trap/context.rs::TrapContext` is `#[repr(C)]`: `x[32]`, `sstatus`, `sepc`, then `kernel_satp`, `user_satp`, `kernel_sp`, and `trap_handler`. Keep Rust field order and assembly offsets synchronized.
- `trap_handler(context: &mut TrapContext)` advances `sepc` by four for `ecall`, dispatches `a7` with `a0..a2`, and writes the return value to `a0`. Store faults/page faults terminate the process with `-2`; illegal instructions use `-3`; other exceptions currently panic. Supervisor timer interrupts rearm the timer and yield.
- `__restore` expects the trap-context address in `a0`, restores state, switches to the user page table, flushes the TLB, and executes `sret`. Both handler return and initial task entry use this path.
- `task/context.rs::TaskContext` stores `ra`, `sp`, and `s0..s11`. `goto_restore(TRAP_CONTEXT)` relocates the restore entry to `TRAMPOLINE + (__restore - strampoline)`.
- `task/switch.S::__switch` saves/restores the callee-saved context, sets `a0` to the restored stack pointer, and returns. Preserve that `a0` setup for first entry into `__restore`.
- `timer.rs` uses `CLOCK_FREQ = 10_000_000` and `TICK_PER_SEC = 100` for roughly 10ms time slices.

The trampoline entry assumes a trap from user mode; a fault inside the kernel is not handled by a separate kernel-trap entry. Avoid introducing kernel accesses that fault and recursively reenter this path.

## System Calls & File Descriptors

`src/syscall.rs` dispatches using the following numbers, mirrored in `user/src/config.rs`. The numbers follow the Linux RISC-V ABI, but several signatures and semantics are specific to this OS.

| Name | Number | Current behavior |
| --- | --- | --- |
| `close` | 57 | Remove a descriptor; invalid/already closed returns `-1` |
| `read` | 63 | Read through a readable file descriptor |
| `write` | 64 | Write through a writable file descriptor |
| `exit` | 93 | Become Zombie, release resources, and schedule away |
| `yield` | 124 | Requeue the current process |
| `get_time` | 169 | Return raw `time` CSR ticks, not milliseconds or `gettimeofday` data |
| `getpid` | 172 | Return the current PID |
| `fork` | 220 | Duplicate the process and enqueue the child |
| `exec` | 221 | Execute an embedded app named by a NUL-terminated string |
| `waitpid` | 260 | Poll/reap a matching child and write an `i32` exit code |

Unsupported syscall numbers currently panic. When adding a syscall, update both configuration modules, kernel dispatch/implementation, and the user wrapper.

`src/fs.rs` defines the `File: Send + Sync` trait with `readable`, `writable`, `read`, and `write`; `src/fs/stdio.rs` implements `Stdin`/`Stdout`. This is a file abstraction, not a disk filesystem: app loading still uses embedded binaries and there is no `open`, path lookup, or persistent storage.

Each process starts with `fd_table: Vec<Option<Arc<dyn File>>>`: fd 0 is stdin, fd 1 is stdout, and fd 2 is stderr backed by another `Stdout`. `sys_read`/`sys_write` validate the descriptor and access direction, translate buffers, then call the file object. `Stdin::read` currently asserts a one-byte buffer and polls SBI input, yielding when none is available. `Stdout::write` outputs bytes through SBI.

`fork` clones the descriptor table and its `Arc`s: file objects are shared, while closing a descriptor only changes that process's table. Closing fd 1 leaves fd 2 usable. `exec` preserves the descriptor table; exit clears it. `alloc_fd` finds an empty slot or appends one, but does not install a file object.

## User Space

`user/src/lib.rs::_start` clears BSS, initializes the user heap, calls a weak `main` overridden by the app, and exits with its return value. `user/src/syscall.rs` wraps `ecall`; the library exports process, I/O, timing, and wait helpers. `exec` callers currently supply the trailing `\0` themselves.

The shell accepts an embedded app name as a whole line, forks, executes it in the child, and waits in the parent. It supports backspace/delete but no argument parsing or pipelines. Useful apps:

| App | Purpose |
| --- | --- |
| `initproc`, `shell` | Init/reaping and interactive command execution |
| `hello`, `print_ABC` | User output and cooperative yields |
| `bad_address`, `bad_instructions`, `bad_register` | Deliberate user faults to exercise isolation |
| `orphan_test` | Parent exits first; init adopts/reaps a child that exits with 42 |
| `indep_fd` | Close stdout and continue writing through stderr |
| `re_rls` | Close stdin twice; the second close fails |
| `stdout_error` | Attempt output after closing stdout |

## Debugging & Validation

Build user programs before the kernel, then use QEMU for integration checks. There is no repository test harness configured for this bare-metal target; ordinary `cargo test` is not the normal validation path.

For process/I/O changes, boot to `>> ` and run relevant shell apps. Check that the shell returns after each child, deliberate faults kill only the child, and orphan/descriptor behavior matches the app's purpose. Waiting at the shell until `timeout` exits with 124 is expected; inspect console output to distinguish a working prompt from a hang.

For GDB, start the exact kernel image explicitly (the VS Code launch configuration targets the debug image):

```bash
timeout 60 qemu-system-riscv64 -machine virt -nographic -bios default \
  -kernel target/riscv64gc-unknown-none-elf/debug/my_os -s -S
# In another terminal:
gdb-multiarch target/riscv64gc-unknown-none-elf/debug/my_os
# target remote :1234
```

For hangs, add `-d int -D /tmp/qemu_int.log` for exception traces, or `-d mmu -D /tmp/qemu_mmu.log` for MMU logs. Use current symbols/disassembly rather than hardcoded addresses from an earlier build. GDB's `monitor xp/... <physical-address>` reads physical memory; compare saved trap state, live CSRs, and hardware logs when they disagree. Under `-nographic`, use `Ctrl-A x` to exit or an external timeout.

`debug_insight.md` contains useful historical debugging techniques, but its task model, sample addresses, build assumptions, and suggested regression flow can be stale. Verify them against the current source.

## Code & Repository Conventions

- Rust 2024 syntax: `unsafe extern "C"`, `#[unsafe(no_mangle)]`, and `#[unsafe(link_section = "...")]`.
- Assembly is included with `global_asm!(include_str!(...))`; keep context layouts, symbols, and assembly offsets synchronized.
- Dead code is allowed for this early-stage kernel. Some older implementations remain commented out; distinguish them from active code.
- `SyncRefCell` is a `RefCell` wrapper with an unsafe `Sync` implementation for this single-core design. Release borrows of scheduler/task/global state before yielding or switching contexts; a borrow held by a suspended task can fail in another task.
- Keep page-table/data-frame owners alive while mappings are used. Keep kernel-stack/PID cleanup aligned with process lifetime and zombie reaping.
- SBI I/O is centralized in `src/sbi.rs`: legacy calls 0 (timer), 1 (putchar), 2 (getchar), and 8 (shutdown). Console/logging and file objects use these wrappers.
- Kernel logs use `log` through `src/logging.rs`; panic logs and shuts down via SBI. User console macros support stdout and stderr.
- `user/` is a separate nested Git repository and is ignored by the root repository. Inspect changes with both `git status` and `git -C user status`; root diffs do not include user changes. If commits are requested, commit user changes within that repository.
