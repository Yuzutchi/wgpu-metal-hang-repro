# wgpu Metal hang reproduction

When macOS aborts a Metal command buffer (here because a shader hangs the GPU), wgpu reports nothing: no device-lost callback, no uncaptured error, no error scope. The submitted work is silently missing.

## Run

```sh
cargo run --release -- 0           # control: frame 1 reads a value in [1, 2)
cargo run --release -- 200000000   # hangs the GPU briefly
```

**Warning:** the second command hangs the GPU for the whole system for a moment, and macOS discards other apps' GPU work too.

## Reading the output

Frame 1 is a draw whose fragment shader loops `<iterations>` times per pixel; frame 2 is a separate submission that only clears to 2.0. For frame 1:

- Between 1 and 2: the draw ran;
- -1 (a sentinel written before the copy): the readback copy was lost;
- anything else, usually 0: the draw was lost.

If wgpu reported the abort, a `device lost` or `uncaptured error` line would be printed, or the error scope would not be `None`, but only the system log shows the abort.

## Tested with

wgpu 30.0.2 (pinned in `Cargo.lock`), Apple M5 Pro, macOS 27.2.
