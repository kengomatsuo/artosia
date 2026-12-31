# Changed copies of other people's crates

- `wgpu-hal`: 30.0.1 from crates.io (MIT or Apache-2.0), without its examples. The change is `src/dx12/ready.rs` and the
  two lines that call it (`dx12/mod.rs`, `dx12/shader_compilation.rs`): bytecode that ships with the program is used in
  place of Windows' shader compiler. When Rune moves to another wgpu, copy that version here and make the same change.
