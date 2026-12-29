//! vdiskchain-rust — original host-side companion for ventoy/vdiskchain.
//! Upstream is an iPXE-based chainloader binary; this tool does not
//! chainload anything. It inspects vDisk files and generates the
//! bootloader configuration snippets that invoke vdiskchain.
// Shared clean-room vDisk header inspection (duplicated per repo so
// each repository stands alone).
use std::fs::File;
use std::io::{Read, Seek, SeekFrom};

#[derive(Debug, PartialEq)]
pub struct VdiskInfo {
    pub format: &'static str,
    pub detail: String,
    pub file_size: u64,
    pub fixed: Option<bool>,
}

pub fn inspect_bytes(head: &[u8], tail: &[u8], file_size: u64) -> VdiskInfo {
    // VHD: 512-byte footer at end, cookie "conectix", disk type BE u32
    // at footer+60 (2=fixed, 3=dynamic, 4=differencing).
    if tail.len() >= 512 && &tail[tail.len() - 512..tail.len() - 504] == b"conectix" {
        let f = &tail[tail.len() - 512..];
        let ty = u32::from_be_bytes([f[60], f[61], f[62], f[63]]);
        let current = u64::from_be_bytes(f[48..56].try_into().unwrap());
        let (name, fixed) = match ty {
            2 => ("fixed", Some(true)),
            3 => ("dynamic", Some(false)),
            4 => ("differencing", Some(false)),
            _ => ("unknown type", None),
        };
        return VdiskInfo { format: "vhd", file_size, fixed,
            detail: format!("VHD {name} (type {ty}), virtual size {current} bytes") };
    }
    if head.len() >= 8 && &head[0..8] == b"vhdxfile" {
        return VdiskInfo { format: "vhdx", file_size, fixed: Some(false),
            detail: "VHDX (not a Ventoy Linux vDisk format; use fixed VHD/VDI/raw)".into() };
    }
    // VDI: signature 0xbeda107f LE at offset 64, image type u32 at 76
    // (1=dynamic, 2=fixed).
    if head.len() >= 80 && u32::from_le_bytes(head[64..68].try_into().unwrap()) == 0xbeda_107f {
        let ty = u32::from_le_bytes(head[76..80].try_into().unwrap());
        let (name, fixed) = match ty {
            1 => ("dynamic", Some(false)),
            2 => ("fixed", Some(true)),
            _ => ("unknown type", None),
        };
        return VdiskInfo { format: "vdi", file_size, fixed,
            detail: format!("VDI {name} (type {ty})") };
    }
    if head.len() >= 4 && &head[0..4] == b"QFI\xfb" {
        return VdiskInfo { format: "qcow2", file_size, fixed: Some(false),
            detail: "qcow2 (not supported as a Ventoy Linux vDisk)".into() };
    }
    let has_part_table = head.len() >= 512 && head[510] == 0x55 && head[511] == 0xAA;
    VdiskInfo { format: "raw", file_size, fixed: Some(true),
        detail: if has_part_table {
            "raw disk image with MBR/GPT protective signature".into()
        } else {
            "no VHD/VDI/VHDX/qcow2 header AND no partition-table signature: probably not a bootable vDisk".into()
        } }
}

pub fn inspect_file(path: &str) -> Result<VdiskInfo, String> {
    let mut f = File::open(path).map_err(|e| format!("cannot open {path}: {e}"))?;
    let size = f.metadata().map_err(|e| e.to_string())?.len();
    let mut head = vec![0u8; 4096];
    let n = f.read(&mut head).map_err(|e| e.to_string())?;
    head.truncate(n);
    let tail_len = usize::min(512, size as usize);
    let mut tail = vec![0u8; tail_len];
    if tail_len > 0 {
        f.seek(SeekFrom::Start(size - tail_len as u64)).map_err(|e| e.to_string())?;
        f.read_exact(&mut tail).map_err(|e| e.to_string())?;
    }
    Ok(inspect_bytes(&head, &tail, size))
}

/// Ventoy Linux vDisk files carry a `.vtoy` suffix after the format
/// extension, e.g. `ubuntu.vhd.vtoy`.
pub fn vtoy_name_ok(name: &str) -> bool {
    let lower = name.to_ascii_lowercase();
    [".vhd.vtoy", ".vdi.vtoy", ".raw.vtoy", ".img.vtoy"]
        .iter().any(|s| lower.ends_with(s) && lower.len() > s.len())
}
use std::process::ExitCode;

pub fn valid_vdisk_path(p: &str) -> Result<(), String> {
    if !p.starts_with('/') {
        return Err(format!("vdisk path must be absolute from the partition root, got '{p}'"));
    }
    if p.contains([' ', '"', '\'', '\n', '\r', ';', '$', '`', '\\']) {
        return Err(format!("vdisk path contains characters unsafe in bootloader config: '{p}'"));
    }
    if p.contains("//") || p.split('/').any(|c| c == "..") {
        return Err(format!("vdisk path must be normalised: '{p}'"));
    }
    Ok(())
}

/// Bootloader snippets following the public vdiskchain usage docs.
/// `chain` is where the vdiskchain binary lives (partition-relative).
pub fn config(bootloader: &str, chain: &str, vdisk: &str) -> Result<String, String> {
    valid_vdisk_path(vdisk)?;
    valid_vdisk_path(chain)?;
    Ok(match bootloader {
        "grub2-efi" => format!(
            "menuentry \"Linux vDisk {vdisk}\" {{\n    insmod part_gpt\n    insmod fat\n    chainloader {chain} vdisk={vdisk}\n}}\n"),
        "grub2-bios" => format!(
            "menuentry \"Linux vDisk {vdisk}\" {{\n    linux16 {chain_dir}/ipxe.krn vdisk={vdisk}\n    initrd16 {chain}\n}}\n",
            chain_dir = chain.rsplit_once('/').map(|(d, _)| if d.is_empty() { "" } else { d }).unwrap_or("")),
        "grub4dos" => format!(
            "title Linux vDisk {vdisk}\nkernel {chain_dir}/ipxe.krn vdisk={vdisk}\ninitrd {chain}\n",
            chain_dir = chain.rsplit_once('/').map(|(d, _)| if d.is_empty() { "" } else { d }).unwrap_or("")),
        "refind" => format!(
            "menuentry \"Linux vDisk\" {{\n    loader {chain}\n    options \"vdisk={vdisk}\"\n}}\n"),
        "systemd-boot" => format!(
            "title Linux vDisk {vdisk}\nefi {chain}\noptions vdisk={vdisk}\n"),
        other => return Err(format!(
            "unknown bootloader '{other}' (use grub2-efi|grub2-bios|grub4dos|refind|systemd-boot)")),
    })
}

fn usage() -> &'static str {
    "vdiskchain-rust 0.1.0 — vDisk inspector + chainload config generator (not a bootloader)\n\
     usage:\n  vdiskchain-rust inspect <vdisk-file>\n\
       vdiskchain-rust config <grub2-efi|grub2-bios|grub4dos|refind|systemd-boot> <vdiskchain-path> <vdisk-path>\n\
       vdiskchain-rust check-name <file-name>\n\
     note: the vDisk must sit on FAT32/NTFS/exFAT/XFS/Ext2/3/4/UDF for upstream vdiskchain"
}

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let result: Result<String, String> = match args.first().map(|s| s.as_str()) {
        Some("inspect") if args.len() >= 2 => inspect_file(&args[1]).map(|i| format!(
            "file: {}\nsize: {} bytes\nformat: {}\ndetail: {}\nfixed-size: {}\nvtoy name: {}\n",
            args[1], i.file_size, i.format, i.detail,
            match i.fixed { Some(true) => "yes", Some(false) => "no", None => "unknown" },
            if vtoy_name_ok(&args[1]) { "ok" } else { "missing .vhd.vtoy/.vdi.vtoy/.raw.vtoy suffix" })),
        Some("config") if args.len() >= 4 => config(&args[1], &args[2], &args[3]),
        Some("check-name") if args.len() >= 2 =>
            if vtoy_name_ok(&args[1]) { Ok(format!("ok: {}\n", args[1])) }
            else { Err(format!("name must end .vhd.vtoy/.vdi.vtoy/.raw.vtoy: {}", args[1])) },
        Some("--version") => Ok("vdiskchain-rust 0.1.0\n".into()),
        _ => { eprintln!("{}", usage()); return ExitCode::from(2); }
    };
    match result {
        Ok(s) => { print!("{s}"); ExitCode::SUCCESS }
        Err(e) => { eprintln!("error: {e}"); ExitCode::from(1) }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test] fn vhd_fixed_and_dynamic() {
        let mut tail = vec![0u8; 512];
        tail[0..8].copy_from_slice(b"conectix");
        tail[48..56].copy_from_slice(&(1u64 << 30).to_be_bytes());
        tail[60..64].copy_from_slice(&2u32.to_be_bytes());
        let i = inspect_bytes(&[], &tail, 1 << 30);
        assert_eq!(i.format, "vhd");
        assert_eq!(i.fixed, Some(true));
        tail[60..64].copy_from_slice(&3u32.to_be_bytes());
        assert_eq!(inspect_bytes(&[], &tail, 0).fixed, Some(false));
    }
    #[test] fn vdi_and_raw() {
        let mut head = vec![0u8; 512];
        head[64..68].copy_from_slice(&0xbeda_107fu32.to_le_bytes());
        head[76..80].copy_from_slice(&2u32.to_le_bytes());
        let i = inspect_bytes(&head, &[], 0);
        assert_eq!((i.format, i.fixed), ("vdi", Some(true)));
        assert_eq!(inspect_bytes(&[0u8; 512], &[], 0).format, "raw");
        assert_eq!(inspect_bytes(b"vhdxfile....", &[], 0).format, "vhdx");
    }
    #[test] fn names_and_configs() {
        assert!(vtoy_name_ok("ubuntu.vhd.vtoy"));
        assert!(!vtoy_name_ok("ubuntu.vhd"));
        assert!(!vtoy_name_ok(".vhd.vtoy"));
        let c = config("grub2-efi", "/vdiskchain", "/vdisk/ubuntu.vhd.vtoy").unwrap();
        assert!(c.contains("chainloader /vdiskchain vdisk=/vdisk/ubuntu.vhd.vtoy"));
        let b = config("grub2-bios", "/boot/vdiskchain", "/a.vdi.vtoy").unwrap();
        assert!(b.contains("linux16 /boot/ipxe.krn vdisk=/a.vdi.vtoy"));
        assert!(b.contains("initrd16 /boot/vdiskchain"));
        assert!(config("refind", "/vdiskchain", "relative.vhd.vtoy").is_err());
        assert!(config("refind", "/vdiskchain", "/a b.vhd.vtoy").is_err());
        assert!(config("lilo", "/vdiskchain", "/a.vhd.vtoy").is_err());
    }
}
