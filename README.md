# vdiskchain-rust

Linux vDisk inspector and chainload config generator — rust edition.

> **Honest scope.** Upstream: ventoy/vdiskchain is an iPXE-based binary that chainloads a Ventoy Linux vDisk from GRUB2/grub4dos/rEFInd/systemd-boot.
> This is original clean-room code written for this repository. It does
> **not** chainload or boot anything; you still need the upstream vdiskchain binary (and ipxe.krn for BIOS). Blood reads the whole file to inspect it; Rust reads only head/tail.

## What it does

It can inspect a vDisk file (fixed/dynamic VHD, VDI, VHDX, qcow2, raw), check the `.vtoy` naming rule, and generate ready-to-paste chainload snippets for grub2-efi, grub2-bios, grub4dos, rEFInd and systemd-boot following the public upstream usage.

## Usage

```
vdiskchain-rust inspect <vdisk-file> | config <bootloader> <vdiskchain-path> <vdisk-path> | check-name <name>
vdiskchain-rust --version
```

## Build and test

Rust, std-only, no dependencies.

```
cargo build --release && cargo test
```

## Licence

GPL-3.0-or-later. See `LICENSE`. Not affiliated with the Ventoy project;
file formats and command layouts follow public documentation.
AI-generated, human-reviewed.
