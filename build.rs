//! Embeds the icon and version details without needing a resource compiler:
//! writes a small COFF object with a `.rsrc` section and links it.

use std::path::PathBuf;
use std::{env, fs};

const RT_ICON: u32 = 3;
const RT_GROUP_ICON: u32 = 14;
const RT_VERSION: u32 = 16;

fn main() {
    println!("cargo:rerun-if-changed=assets/icon.ico");
    println!("cargo:rerun-if-changed=build.rs");
    if env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows") {
        panic!("RustyShot only runs on Windows");
    }
    let (machine, reloc) = match env::var("CARGO_CFG_TARGET_ARCH").as_deref() {
        Ok("x86_64") => (0x8664u16, 3u16),
        Ok("aarch64") => (0xAA64, 2),
        _ => return, // Builds fine, only without an icon.
    };

    let ico = fs::read("assets/icon.ico").expect("assets/icon.ico");
    let count = u16::from_le_bytes([ico[4], ico[5]]);
    let mut icons = Vec::new();
    let mut group = ico[..6].to_vec();
    for i in 0..count as usize {
        let e = &ico[6 + i * 16..22 + i * 16];
        let at = |o: usize| u32::from_le_bytes(e[o..o + 4].try_into().unwrap()) as usize;
        icons.push((i as u32 + 1, ico[at(12)..at(12) + at(8)].to_vec()));
        group.extend(&e[..12]);
        group.extend((i as u16 + 1).to_le_bytes());
    }
    let types = [
        (RT_ICON, icons),
        (RT_GROUP_ICON, vec![(1, group)]),
        (RT_VERSION, vec![(1, version_info())]),
    ];

    let obj = coff(machine, reloc, &types);
    let path = PathBuf::from(env::var("OUT_DIR").unwrap()).join("resource.o");
    fs::write(&path, obj).unwrap();
    println!("cargo:rustc-link-arg-bins={}", path.display());
}

type Types<'a> = [(u32, Vec<(u32, Vec<u8>)>)];

/// Three directory levels (type, id, language), then data entries, then data.
fn coff(machine: u16, reloc_type: u16, types: &Types) -> Vec<u8> {
    let n: usize = types.iter().map(|t| t.1.len()).sum();
    let dir = |entries: usize| {
        let mut d = vec![0u8; 14];
        d.extend((entries as u16).to_le_bytes());
        d
    };
    let mut names = 16 + 8 * types.len();
    let mut langs = names + types.iter().map(|t| 16 + 8 * t.1.len()).sum::<usize>();
    let mut entries = langs + 24 * n;
    let mut data = entries + 16 * n;

    let mut root = dir(types.len());
    let (mut l2, mut l3, mut l4, mut blob) = (vec![], vec![], vec![], vec![]);
    let mut relocs = Vec::new();
    let put = |v: &mut Vec<u8>, a: u32, b: u32| {
        v.extend(a.to_le_bytes());
        v.extend(b.to_le_bytes());
    };
    const SUBDIR: u32 = 0x8000_0000;
    for (ty, items) in types {
        put(&mut root, *ty, names as u32 | SUBDIR);
        names += 16 + 8 * items.len();
        l2.extend(dir(items.len()));
        for (id, bytes) in items {
            put(&mut l2, *id, langs as u32 | SUBDIR);
            langs += 24;
            l3.extend(dir(1));
            put(&mut l3, 0x409, entries as u32);
            relocs.push(entries as u32);
            entries += 16;
            put(&mut l4, data as u32, bytes.len() as u32);
            put(&mut l4, 0, 0);
            blob.extend(bytes);
            blob.resize(blob.len().next_multiple_of(8), 0);
            data += bytes.len().next_multiple_of(8);
        }
    }
    let section = [root, l2, l3, l4, blob].concat();

    let relocs_at = 60 + section.len() as u32;
    let symbols_at = relocs_at + relocs.len() as u32 * 10;
    let mut o = Vec::new();
    // File header
    o.extend(machine.to_le_bytes());
    o.extend(1u16.to_le_bytes());
    o.extend(0u32.to_le_bytes());
    o.extend(symbols_at.to_le_bytes());
    o.extend(1u32.to_le_bytes());
    o.extend(0u32.to_le_bytes());
    // Section header
    o.extend(b".rsrc\0\0\0");
    o.extend([0; 8]);
    o.extend((section.len() as u32).to_le_bytes());
    o.extend(60u32.to_le_bytes());
    o.extend(relocs_at.to_le_bytes());
    o.extend(0u32.to_le_bytes());
    o.extend((relocs.len() as u16).to_le_bytes());
    o.extend(0u16.to_le_bytes());
    o.extend(0x4030_0040u32.to_le_bytes()); // initialised data, readable, 4-byte aligned
    o.extend(section);
    for r in relocs {
        o.extend(r.to_le_bytes());
        o.extend(0u32.to_le_bytes());
        o.extend(reloc_type.to_le_bytes());
    }
    // One symbol, the section itself, and an empty string table
    o.extend(b".rsrc\0\0\0");
    o.extend(0u32.to_le_bytes());
    o.extend(1u16.to_le_bytes());
    o.extend(0u16.to_le_bytes());
    o.extend([3, 0]);
    o.extend(4u32.to_le_bytes());
    o
}

fn wide(s: &str) -> Vec<u8> {
    s.encode_utf16().chain([0]).flat_map(u16::to_le_bytes).collect()
}

/// A `VS_VERSIONINFO` node: length, value length, type, key, value, children.
fn node(key: &str, text: bool, value: &[u8], children: &[Vec<u8>]) -> Vec<u8> {
    let mut v = vec![0, 0];
    let value_len = if text { value.len() / 2 } else { value.len() };
    v.extend((value_len as u16).to_le_bytes());
    v.extend((text as u16).to_le_bytes());
    v.extend(wide(key));
    v.resize(v.len().next_multiple_of(4), 0);
    v.extend(value);
    for c in children {
        v.resize(v.len().next_multiple_of(4), 0);
        v.extend(c);
    }
    let n = v.len() as u16;
    v[..2].copy_from_slice(&n.to_le_bytes());
    v
}

/// The name that Task Manager and Explorer show.
fn version_info() -> Vec<u8> {
    let version = env::var("CARGO_PKG_VERSION").unwrap();
    let p: Vec<u32> = version.split('.').map(|x| x.parse().unwrap_or(0)).collect();
    let (hi, lo) = (p[0] << 16 | p[1], p[2] << 16);
    let fixed: Vec<u8> = [0xFEEF04BD, 0x10000, hi, lo, hi, lo, 0x3F, 0, 0x40004, 1, 0, 0, 0]
        .into_iter()
        .flat_map(u32::to_le_bytes)
        .collect();
    let s = |k: &str, v: &str| node(k, true, &wide(v), &[]);
    let table = node("040904B0", true, &[], &[
        s("FileDescription", "RustyShot"),
        s("ProductName", "RustyShot"),
        s("FileVersion", &version),
        s("ProductVersion", &version),
        s("OriginalFilename", "rusty-shot.exe"),
        s("LegalCopyright", "MIT License"),
    ]);
    let lang: Vec<u8> = [0x409u16, 0x4B0].into_iter().flat_map(u16::to_le_bytes).collect();
    node("VS_VERSION_INFO", false, &fixed, &[
        node("StringFileInfo", true, &[], &[table]),
        node("VarFileInfo", true, &[], &[node("Translation", false, &lang, &[])]),
    ])
}
