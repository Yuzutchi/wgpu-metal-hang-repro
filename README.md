# wgpu Metal hang reproduction

When macOS aborts a Metal command buffer (here because a shader hangs the GPU), wgpu reports nothing: no device-lost callback, no uncaptured error, no error scope. The submitted work is silently missing.

```sh
cargo run --release -- 0           # control
cargo run --release -- 200000000
```

**Warning:** the second command hangs the GPU for the whole system for a moment, and macOS discards other apps' GPU work too.

Frame 1 is a draw whose fragment shader loops `<iterations>` times per pixel; frame 2 is a separate submission that only clears to 2.0. For frame 1:

- Between 1 and 2: the draw ran;
- -1 (a sentinel written before the copy): the readback copy was lost;
- anything else, usually 0: the draw was lost.

If wgpu reported the abort, a `device lost` or `uncaptured error` line would be printed, or the error scope would not be `None`, but only the system log shows the abort.

## Tested with

wgpu 30.0.2 (pinned in `Cargo.lock`), Apple M5 Pro, macOS 27.2, 2026-12-08:

```text
$ cargo run --release -- 200000000
frame 1 (loop 200000000): 0 (expected 1-2)
frame 2 (clear only): 2 (expected 2)
error scope: None
```

System log for the same run:

```text
2026-12-08 13:33:25.555 E  TouchBarServer[2905:6797e6] (Metal) Execution of thecommand buffer was aborted due to an error during execution. Discarded (victim of GPU error/recovery)
 (00000005:kIOGPUCommandBufferCallbackErrorInnocentVictim)
2026-12-08 13:33:25.555 E  wgpu-metal-hang-repro[45558:67abdd] (Metal) Execution of the command buffer was aborted due to an error during execution. Caused GPU Hang Error (00000003:
kIOGPUCommandBufferCallbackErrorHang)
2026-12-08 13:33:25.555 E  wgpu-metal-hang-repro[45558:67abdd] (Metal) Execution of the command buffer was aborted due to an error during execution. Discarded (victim of GPU error/r
ecovery) (00000005:kIOGPUCommandBufferCallbackErrorInnocentVictim)
