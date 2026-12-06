//! The `CONFIG` tables of the linked binary (R26.4): located through the
//! `RSK_CONFIG_IMAGE` and `RSK_CONFIG_CHECKSUM` symbols, decoded with the
//! Kernel's documented table encoding (`rsk_kernel::arch::bound::config_crc`
//! states the byte order; the kind, policy, and response codes are those of
//! `rsk_logic::logic`), and checksummed with CRC-32 (IEEE 802.3), the
//! Kernel's own choice (R12.3). Restated here, not imported: the Config_Checker
//! shares no code with the Generator or the Kernel (R26.1).

/// The kind, MIT policy and response codes (`rsk_logic::logic::KIND_*`,
/// `MIT_*`, `RESP_*`), stated in `tables_v`, the verified table builder.
pub use crate::tables_v::{KIND_PERIODIC, KIND_SPORADIC, MIT_DEFER, MIT_DISCARD, RESP_END_JOB, RESP_RECORD_AND_CONTINUE, RESP_RECORD_ONLY, RESP_RESTART_PARTITION, RESP_SAFE_STATE, RESP_STOP_PARTITION};
/// No release slot (`NO_SLOT`).
pub const NO_SLOT: u8 = 0xFF;

/// The response code of a declared response name (`tables_v::response_code`,
/// verified against `tables_v::response_of`).
pub fn response_code(name: &str) -> Option<u8> {
    crate::tables_v::response_code(name)
}

/// The level code of a declared level (`A` = 0 ... `E` = 4;
/// `tables_v::level_code`, verified against `tables_v::level_of`).
pub fn level_code(name: &str) -> Option<u8> {
    crate::tables_v::level_code(name)
}

/// An image as found in the binary.
pub struct Image {
    pub address: u32,
    pub bytes: Vec<u8>,
    pub stored_checksum: u32,
}

/// Locates and reads an image symbol and its checksum symbol. Each is
/// found by `rsk_elf::Elf::symbol_named` (the verified lookup, since
/// 2026-11-26: the first object symbol whose name bytes in the string
/// table are exactly the name; until then a search of the symbol list for
/// an equal name, which for these names finds the same entry).
pub fn extract_named(elf_bytes: &[u8], image_symbol: &str, checksum_symbol: &str) -> Result<Image, String> {
    let elf = rsk_elf::Elf::parse(elf_bytes.to_vec()).map_err(|e| format!("binary: {e}"))?;
    let image = elf
        .symbol_named(image_symbol, true)
        .map_err(|e| format!("binary: {e}"))?
        .ok_or_else(|| format!("binary: no {image_symbol} symbol (is this a Flight_Build?)"))?;
    let checksum = elf
        .symbol_named(checksum_symbol, true)
        .map_err(|e| format!("binary: {e}"))?
        .ok_or_else(|| format!("binary: no {checksum_symbol} symbol"))?;
    let bytes = elf.read_at(image.address(), image.size as usize).map_err(|e| format!("binary: {image_symbol}: {e}"))?;
    let c = elf.read_at(checksum.address(), 4).map_err(|e| format!("binary: {checksum_symbol}: {e}"))?;
    Ok(Image { address: image.address(), bytes, stored_checksum: u32::from_le_bytes([c[0], c[1], c[2], c[3]]) })
}

/// The text of a version symbol of the Kernel (R6.7: `RSK_KERNEL_VERSION`,
/// `RSK_PROFILE_VERSION`, `RSK_PROFILE_VARIANT`), a byte string padded with
/// zeros; `None` when the binary has no such symbol.
pub fn version_symbol(elf_bytes: &[u8], name: &str) -> Result<Option<String>, String> {
    let elf = rsk_elf::Elf::parse(elf_bytes.to_vec()).map_err(|e| format!("binary: {e}"))?;
    let Some(sym) = elf.symbol_named(name, true).map_err(|e| format!("binary: {e}"))? else { return Ok(None) };
    let bytes = elf.read_at(sym.address(), sym.size as usize).map_err(|e| format!("binary: {name}: {e}"))?;
    let end = bytes.iter().position(|b| *b == 0).unwrap_or(bytes.len());
    String::from_utf8(bytes[..end].to_vec()).map(Some).map_err(|_| format!("binary: {name} is not text"))
}

/// Locates and reads `RSK_CONFIG_IMAGE` and `RSK_CONFIG_CHECKSUM`.
pub fn extract(elf_bytes: &[u8]) -> Result<Image, String> {
    extract_named(elf_bytes, "RSK_CONFIG_IMAGE", "RSK_CONFIG_CHECKSUM")
}

/// The content of `RSK_PPI` (docs/pacemaker PM33.4): the channel table the
/// Kernel writes from, three words per channel; `None` when the binary has
/// no such symbol.
pub fn ppi_symbol(elf_bytes: &[u8]) -> Result<Option<Vec<u8>>, String> {
    let elf = rsk_elf::Elf::parse(elf_bytes.to_vec()).map_err(|e| format!("binary: {e}"))?;
    let Some(sym) = elf.symbol_named("RSK_PPI", true).map_err(|e| format!("binary: {e}"))? else { return Ok(None) };
    elf.read_at(sym.address(), sym.size as usize).map(Some).map_err(|e| format!("binary: RSK_PPI: {e}"))
}

/// Locates and reads `RSK_STOP_WORK_IMAGE` and `RSK_STOP_WORK_CHECKSUM`
/// (R14.10, R24.1; 2026-12-04): the stop and restart counts the binary
/// records. `None` only when the binary has no such symbol.
pub fn extract_stop_work(elf_bytes: &[u8]) -> Result<Option<Image>, String> {
    let elf = rsk_elf::Elf::parse(elf_bytes.to_vec()).map_err(|e| format!("binary: {e}"))?;
    if elf.symbol_named("RSK_STOP_WORK_IMAGE", true).map_err(|e| format!("binary: {e}"))?.is_none() {
        return Ok(None);
    }
    extract_named(elf_bytes, "RSK_STOP_WORK_IMAGE", "RSK_STOP_WORK_CHECKSUM").map(Some)
}

/// Locates and reads `RSK_ENDPOINT_IMAGE` and `RSK_ENDPOINT_CHECKSUM`
/// (task 21.2), absent from binaries built before Endpoints existed.
pub fn extract_endpoints(elf_bytes: &[u8]) -> Result<Option<Image>, String> {
    // Absent only when the binary has no such symbol. Until 2026-11-29
    // every failure that named the symbol was taken for its absence, so an
    // image whose bytes could not be read (a symbol outside every section,
    // a size past the section's end) passed for a binary without one.
    let elf = rsk_elf::Elf::parse(elf_bytes.to_vec()).map_err(|e| format!("binary: {e}"))?;
    if elf.symbol_named("RSK_ENDPOINT_IMAGE", true).map_err(|e| format!("binary: {e}"))?.is_none() {
        return Ok(None);
    }
    extract_named(elf_bytes, "RSK_ENDPOINT_IMAGE", "RSK_ENDPOINT_CHECKSUM").map(Some)
}

/// The address and size of the Endpoint storage static of the generated
/// system crate (`<application>_system::ENDPOINT_STORAGE`, found by the
/// path in its mangled name: the static is not exported), `None` when the
/// binary has no such symbol. More than one match is an unusable input.
///
/// The system crate is any crate whose name ends in `_system`
/// (`rsk_system` for the P1 demo). Until 2026-11-24 only `rsk_system` was
/// looked for, and the first other Application with Endpoints (the
/// PACEMAKER experiment's pulse generator, `pacemaker_system`) was
/// reported as having no storage symbol.
pub fn endpoint_storage_symbol(elf_bytes: &[u8]) -> Result<Option<(u32, u32)>, String> {
    let elf = rsk_elf::Elf::parse(elf_bytes.to_vec()).map_err(|e| format!("binary: {e}"))?;
    let symbols = elf.symbols().map_err(|e| format!("binary: {e}"))?;
    let mut found = symbols.iter().filter(|s| s.is_object() && s.name.contains("_system16ENDPOINT_STORAGE"));
    match (found.next(), found.next()) {
        (None, _) => Ok(None),
        (Some(s), None) => Ok(Some((s.address(), s.size))),
        (Some(_), Some(_)) => Err("binary: more than one system crate's ENDPOINT_STORAGE symbol".to_string()),
    }
}

/// The entries of the linker's zero table (`__rsk_bss_table`, three words
/// each: start, end, load address) up to the entry the Kernel's walk
/// stops at (`start == 0 && end == 0`), as `(start, end)`; `None` when
/// the binary has no such symbol. At most `tables_v::INIT_RANGES + 1`
/// entries are read: one more than the Kernel walks, so that a table too
/// long for the walk is seen as such.
pub fn init_table(elf_bytes: &[u8]) -> Result<Option<Vec<(u32, u32)>>, String> {
    let elf = rsk_elf::Elf::parse(elf_bytes.to_vec()).map_err(|e| format!("binary: {e}"))?;
    let Some(sym) = elf.symbol_named("__rsk_bss_table", false).map_err(|e| format!("binary: {e}"))? else { return Ok(None) };
    let mut out = Vec::new();
    for i in 0..=crate::tables_v::INIT_RANGES as u32 {
        let b = elf.read_at(sym.address() + 12 * i, 8).map_err(|e| format!("binary: __rsk_bss_table entry {i}: {e}"))?;
        let (start, end) = (u32::from_le_bytes([b[0], b[1], b[2], b[3]]), u32::from_le_bytes([b[4], b[5], b[6], b[7]]));
        if start == 0 && end == 0 {
            break;
        }
        out.push((start, end));
    }
    Ok(Some(out))
}

/// The entries of the linker's copy table (`__rsk_data_table`, three words
/// each: start, end, load address) up to the entry the reset handler's
/// walk stops at (`start == 0 && end == 0`); `None` when the binary has no
/// such symbol. Read as `init_table` reads the zero table, one entry more
/// than the walk takes.
pub fn data_table(elf_bytes: &[u8]) -> Result<Option<Vec<(u32, u32, u32)>>, String> {
    let elf = rsk_elf::Elf::parse(elf_bytes.to_vec()).map_err(|e| format!("binary: {e}"))?;
    let Some(sym) = elf.symbol_named("__rsk_data_table", false).map_err(|e| format!("binary: {e}"))? else { return Ok(None) };
    let mut out = Vec::new();
    for i in 0..=crate::tables_v::INIT_RANGES as u32 {
        let b = elf.read_at(sym.address() + 12 * i, 12).map_err(|e| format!("binary: __rsk_data_table entry {i}: {e}"))?;
        let word = |k: usize| u32::from_le_bytes([b[k], b[k + 1], b[k + 2], b[k + 3]]);
        if word(0) == 0 && word(4) == 0 {
            break;
        }
        out.push((word(0), word(4), word(8)));
    }
    Ok(Some(out))
}

/// The address of `.vector_table` and its words; and the address of the
/// function or label `name` (the Thumb bit cleared), `None` when the
/// binary has no such symbol.
pub fn vector_table(elf_bytes: &[u8]) -> Result<(u32, Vec<u32>), String> {
    let elf = rsk_elf::Elf::parse(elf_bytes.to_vec()).map_err(|e| format!("binary: {e}"))?;
    let section = elf.section_by_name(".vector_table").ok_or("binary: no .vector_table section")?;
    let data = elf.section_data(section).map_err(|e| format!("binary: .vector_table: {e}"))?;
    Ok((section.addr, data.chunks_exact(4).map(|w| u32::from_le_bytes([w[0], w[1], w[2], w[3]])).collect()))
}

pub fn code_symbol(elf_bytes: &[u8], name: &str) -> Result<Option<u32>, String> {
    let elf = rsk_elf::Elf::parse(elf_bytes.to_vec()).map_err(|e| format!("binary: {e}"))?;
    Ok(elf.symbol_named(name, false).map_err(|e| format!("binary: {e}"))?.map(|s| s.address()))
}

/// Decodes the Endpoint image: the count, the entries, the storage bytes
/// (`image_v::decode_endpoint_image`, proven to accept exactly the
/// encoding of what it returns).
pub fn decode_endpoints(bytes: &[u8]) -> Result<(Vec<EndpointCfg>, u32), String> {
    crate::image_v::decode_endpoint_image(bytes).map_err(|e| refusal("endpoint image", e))
}

/// Locates and reads `RSK_LAYOUT_IMAGE` and `RSK_LAYOUT_CHECKSUM`.
pub fn extract_layout(elf_bytes: &[u8]) -> Result<Image, String> {
    extract_named(elf_bytes, "RSK_LAYOUT_IMAGE", "RSK_LAYOUT_CHECKSUM")
}

/// Decodes the `LAYOUT` image (`rsk_kernel::arch::layout_crc` order;
/// `image_v::decode_layout_image`, proven to accept exactly the encoding
/// of what it returns).
pub fn decode_layout(bytes: &[u8]) -> Result<LayoutImg, String> {
    crate::image_v::decode_layout_image(bytes).map_err(|e| refusal("layout image", e))
}

/// A decoder's refusal, in words.
fn refusal(image: &str, e: DecodeError) -> String {
    match e {
        DecodeError::TooShort => "image too short".to_string(),
        DecodeError::Counts => format!("{image}: implausible table sizes"),
        DecodeError::Flag(at) => format!("{image}: the flag byte at offset {at} is neither 0 nor 1"),
        DecodeError::Trailing(n) => format!("{image}: {n} trailing bytes after the tables"),
    }
}

/// CRC-32 (IEEE 802.3, reflected, init and final XOR all ones) over `bytes`:
/// `image_v::crc32`, proven to compute `image_v::crc32_of` (2026-11-22).
pub fn crc32(bytes: &[u8]) -> u32 {
    crate::image_v::crc32(bytes)
}

pub use crate::image_v::{DecodeError, EndpointCfg, IntervalImg, LayoutImg, PartitionCfg, PartitionLayoutImg, ResourceCfg, Tables, TaskCfg, MAX_KERNEL_WINDOWS, MAX_ROLES, MAX_WINDOWS};

/// Decodes the image in the Kernel's byte order (`config_crc`): NT, NR, NP
/// as u32; per Task priority, partition, kind, offset, period, deadline
/// (u64), budget (u32), mit_policy, fpu; per Resource ceiling, partition;
/// the access matrix Task-major; per Partition level, fault, overrun,
/// deadline responses, mit_threshold (u32); operating_duration (u64); the
/// three slot tables; slot_count. The decoding is `image_v::decode_tables`,
/// proven to accept exactly the encoding of the tables it returns (since
/// 2026-11-21 a flag byte other than 0 or 1 is refused); this function
/// words its refusals.
pub fn decode(bytes: &[u8]) -> Result<Tables, String> {
    crate::image_v::decode_tables(bytes).map_err(|e| refusal("image", e))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A 32-bit Arm ELF of one data section of 8 bytes at 0x2000_0000 and
    /// two object symbols in it: `first` of `size` bytes, and
    /// `RSK_ENDPOINT_CHECKSUM` of 4.
    fn elf_with(first: &str, size: u32) -> Vec<u8> {
        let data: Vec<u8> = vec![1, 2, 3, 4, 5, 6, 7, 8];
        let shstrtab = b"\0.data\0.symtab\0.strtab\0.shstrtab\0".to_vec();
        let mut strtab = vec![0u8];
        strtab.extend_from_slice(first.as_bytes());
        strtab.push(0);
        let second = strtab.len() as u32;
        strtab.extend_from_slice(b"RSK_ENDPOINT_CHECKSUM\0");
        let data_off = 52u32 + 32;
        let shstr_off = data_off + data.len() as u32;
        let strtab_off = shstr_off + shstrtab.len() as u32;
        let symtab_off = strtab_off + strtab.len() as u32;
        let mut symtab = vec![0u8; 16];
        for (name, value, size) in [(1u32, 0x2000_0000u32, size), (second, 0x2000_0004, 4)] {
            symtab.extend_from_slice(&name.to_le_bytes());
            symtab.extend_from_slice(&value.to_le_bytes());
            symtab.extend_from_slice(&size.to_le_bytes());
            symtab.extend_from_slice(&[0x11, 0]); // global object
            symtab.extend_from_slice(&1u16.to_le_bytes());
        }
        let shoff = symtab_off + symtab.len() as u32;
        let mut out = Vec::new();
        out.extend_from_slice(b"\x7fELF\x01\x01\x01");
        out.extend_from_slice(&[0; 9]);
        out.extend_from_slice(&2u16.to_le_bytes());
        out.extend_from_slice(&40u16.to_le_bytes()); // EM_ARM
        out.extend_from_slice(&1u32.to_le_bytes());
        out.extend_from_slice(&0u32.to_le_bytes());
        out.extend_from_slice(&52u32.to_le_bytes());
        out.extend_from_slice(&shoff.to_le_bytes());
        out.extend_from_slice(&0u32.to_le_bytes());
        for v in [52u16, 32, 1, 40, 5, 4] {
            out.extend_from_slice(&v.to_le_bytes());
        }
        for v in [1u32, data_off, 0x2000_0000, 0x2000_0000, 8, 8, 6, 4] {
            out.extend_from_slice(&v.to_le_bytes());
        }
        out.extend_from_slice(&data);
        out.extend_from_slice(&shstrtab);
        out.extend_from_slice(&strtab);
        out.extend_from_slice(&symtab);
        let mut sh = |name: u32, kind: u32, flags: u32, addr: u32, off: u32, size: u32, link: u32, info: u32, entsize: u32| {
            for v in [name, kind, flags, addr, off, size, link, info, 4, entsize] {
                out.extend_from_slice(&v.to_le_bytes());
            }
        };
        sh(0, 0, 0, 0, 0, 0, 0, 0, 0);
        sh(1, 1, 3, 0x2000_0000, data_off, 8, 0, 0, 0);
        sh(7, 2, 0, 0, symtab_off, symtab.len() as u32, 3, 1, 16);
        sh(15, 3, 0, 0, strtab_off, strtab.len() as u32, 0, 0, 0);
        sh(23, 3, 0, 0, shstr_off, shstrtab.len() as u32, 0, 0, 0);
        out
    }

    /// The Endpoint image is absent only from a binary without the symbol
    /// (2026-11-29): one whose bytes cannot be read is an unusable input,
    /// not a binary built before Endpoints existed.
    #[test]
    fn an_endpoint_image_that_cannot_be_read_is_not_an_absent_one() {
        let present = extract_endpoints(&elf_with("RSK_ENDPOINT_IMAGE", 4)).expect("readable").expect("present");
        assert_eq!((present.address, present.bytes, present.stored_checksum), (0x2000_0000, vec![1, 2, 3, 4], 0x0807_0605));
        assert!(extract_endpoints(&elf_with("RSK_OTHER_IMAGE", 4)).expect("readable").is_none());
        // Sixty-four bytes of a section of eight.
        let e = extract_endpoints(&elf_with("RSK_ENDPOINT_IMAGE", 64)).err().expect("refused");
        assert!(e.contains("RSK_ENDPOINT_IMAGE"), "{e}");
    }

    #[test]
    fn crc32_matches_the_ieee_check_value() {
        assert_eq!(crc32(b"123456789"), 0xCBF4_3926);
        assert_eq!(crc32(b""), 0);
    }

    /// R26.4: the CONFIG tables are decoded from their binary image encoding,
    /// and an image with bytes beyond the tables is rejected.
    #[test]
    fn a_synthetic_image_decodes_and_rejects_trailing_bytes() {
        let mut img = Vec::new();
        for n in [1u32, 1, 1] {
            img.extend_from_slice(&n.to_le_bytes());
        }
        img.extend_from_slice(&[7, 0, KIND_PERIODIC]);
        img.extend_from_slice(&0u64.to_le_bytes());
        img.extend_from_slice(&250_000u64.to_le_bytes());
        img.extend_from_slice(&250_000u64.to_le_bytes());
        img.extend_from_slice(&25_000u32.to_le_bytes());
        img.extend_from_slice(&[MIT_DEFER, 0]);
        img.extend_from_slice(&[7, 0]);
        img.push(1);
        img.extend_from_slice(&[0, RESP_RESTART_PARTITION, RESP_RECORD_AND_CONTINUE, RESP_RECORD_ONLY]);
        img.extend_from_slice(&10u32.to_le_bytes());
        img.extend_from_slice(&5_000_000u64.to_le_bytes());
        img.extend_from_slice(&[0, 1, 2, 5]);
        let t = decode(&img).unwrap();
        assert_eq!(t.tasks[0].period, 250_000);
        assert_eq!(t.resources[0].ceiling, 7);
        assert!(t.access[0][0]);
        assert_eq!(t.partitions[0].mit_threshold, 10);
        assert_eq!(t.slot_count, 5);
        // R26.4 (2026-11-21): the image is the encoding of the decoded
        // tables and of no others: with any one byte changed it is not.
        assert!(crate::image_v::image_is(&img, &t));
        for at in 0..img.len() {
            let mut other = img.clone();
            other[at] ^= 1;
            assert!(!crate::image_v::image_is(&other, &t), "byte {at} does not matter to the comparison");
        }
        // A flag byte is 0 or 1 (the Task's floating-point flag, byte 44).
        let mut flag = img.clone();
        flag[44] = 2;
        assert!(decode(&flag).unwrap_err().contains("flag byte at offset 44"));
        img.push(0);
        assert!(decode(&img).unwrap_err().contains("trailing"));
    }

    /// R16.7, R26.4: a `LAYOUT` image and an Endpoint image are the
    /// encodings of what they decode to and of nothing else: every byte
    /// matters to the whole-image comparison.
    #[test]
    fn every_byte_of_a_layout_and_an_endpoint_image_matters() {
        // Three Kernel intervals, the window count, eight window slots, one
        // Partition: two intervals, the stack size, the window count, five
        // window slots (the last byte of each a flag).
        let mut layout: Vec<u8> = (0..18u8).collect();
        layout.push(2);
        layout.extend((0..40u8).map(|b| b.wrapping_mul(7)));
        layout.extend_from_slice(&1u32.to_le_bytes());
        layout.extend((0..17u8).map(|b| b.wrapping_mul(3)));
        for w in 0..5u8 {
            layout.extend_from_slice(&[w, 1, 2, 3, 5, w % 2]);
        }
        let l = decode_layout(&layout).unwrap();
        assert_eq!((l.kernel_windows.len(), l.partitions[0].windows.len()), (MAX_KERNEL_WINDOWS, MAX_WINDOWS));
        assert!(crate::image_v::layout_image_is(&layout, &l));
        for at in 0..layout.len() {
            let mut other = layout.clone();
            other[at] ^= 1;
            assert!(!crate::image_v::layout_image_is(&other, &l), "layout byte {at} does not matter");
        }

        // One Endpoint: capacity, payload, roles, four Tasks, four
        // Partitions, four release flags, the storage offset, sixteen
        // validation flags; then the storage bytes.
        let mut ep = 1u32.to_le_bytes().to_vec();
        ep.extend_from_slice(&[2, 8, 0, 2, 0, 1, 255, 255, 0, 1, 255, 255, 1, 0, 0, 0]);
        ep.extend_from_slice(&0u32.to_le_bytes());
        ep.extend((0..16u8).map(|b| b % 2));
        ep.extend_from_slice(&64u32.to_le_bytes());
        let (table, storage) = decode_endpoints(&ep).unwrap();
        assert_eq!((table[0].payload, table[0].validates[0][1], storage), (8, true, 64));
        assert!(crate::image_v::endpoint_image_is(&ep, &table, storage));
        for at in 0..ep.len() {
            let mut other = ep.clone();
            other[at] ^= 1;
            assert!(!crate::image_v::endpoint_image_is(&other, &table, storage), "endpoint byte {at} does not matter");
        }
    }
}
