//! A zip archive whose files are stored as they are, not compressed. An
//! EPUB and a DOCX are each a zip of XML files, both formats allow stored
//! files, and a novel's text is small, so this is all either needs: the
//! layout of the archive and a checksum. Written here rather than taken
//! from a crate, as the spec's list of dependencies says. (OUT-002,
//! OUT-003)
//!
//! Every name is written as UTF-8 and every size must fit in 32 bits:
//! 4 GB, far beyond any book.

use crate::dates::Civil;

/// The archive holding `files`, in the order given, each a path inside
/// the archive and its bytes, every one dated `at` (seconds since 1970).
/// An EPUB's first file must be its `mimetype`, stored, with nothing
/// added to its header, which is how every file here is written.
pub fn stored(files: &[(&str, &[u8])], at: i64) -> Vec<u8> {
    let (time, date) = dos_time(Civil::of(at));
    let mut out = Vec::new();
    let mut directory = Vec::new();
    for (name, bytes) in files {
        let offset = out.len() as u32;
        let crc = crc32(bytes);
        let size = bytes.len() as u32;
        let name = name.as_bytes();
        // Bit 11: the name is UTF-8. Only set for a name that needs it,
        // so a plain name's header is the one every reader expects.
        let flags: u16 = if name.is_ascii() { 0 } else { 0x0800 };

        // The file's own header, then the file.
        put32(&mut out, 0x0403_4b50);
        put16(&mut out, 20); // the version needed to read it: 2.0
        put16(&mut out, flags);
        put16(&mut out, 0); // stored
        put16(&mut out, time);
        put16(&mut out, date);
        put32(&mut out, crc);
        put32(&mut out, size);
        put32(&mut out, size);
        put16(&mut out, name.len() as u16);
        put16(&mut out, 0); // nothing extra
        out.extend_from_slice(name);
        out.extend_from_slice(bytes);

        // Its entry in the directory at the end.
        put32(&mut directory, 0x0201_4b50);
        put16(&mut directory, 20); // made by version 2.0
        put16(&mut directory, 20);
        put16(&mut directory, flags);
        put16(&mut directory, 0);
        put16(&mut directory, time);
        put16(&mut directory, date);
        put32(&mut directory, crc);
        put32(&mut directory, size);
        put32(&mut directory, size);
        put16(&mut directory, name.len() as u16);
        put16(&mut directory, 0); // nothing extra
        put16(&mut directory, 0); // no comment
        put16(&mut directory, 0); // on the first disk
        put16(&mut directory, 0); // internal attributes
        put32(&mut directory, 0); // external attributes
        put32(&mut directory, offset);
        directory.extend_from_slice(name);
    }
    let directory_at = out.len() as u32;
    let directory_size = directory.len() as u32;
    out.extend_from_slice(&directory);
    // The end of the directory: where it is, and how many files.
    put32(&mut out, 0x0605_4b50);
    put16(&mut out, 0);
    put16(&mut out, 0);
    put16(&mut out, files.len() as u16);
    put16(&mut out, files.len() as u16);
    put32(&mut out, directory_size);
    put32(&mut out, directory_at);
    put16(&mut out, 0); // no comment
    out
}

/// A time and a date as MS-DOS kept them, and zip still does: to two
/// seconds, from 1980.
fn dos_time(at: Civil) -> (u16, u16) {
    let year = at.year.clamp(1980, 2107) as u16;
    let time = ((at.hour as u16) << 11) | ((at.minute as u16) << 5) | ((at.second as u16) / 2);
    let date = (year - 1980) << 9 | (at.month as u16) << 5 | at.day as u16;
    (time, date)
}

fn put16(out: &mut Vec<u8>, n: u16) {
    out.extend_from_slice(&n.to_le_bytes());
}

fn put32(out: &mut Vec<u8>, n: u32) {
    out.extend_from_slice(&n.to_le_bytes());
}

/// The CRC-32 zip checks each file against: the reflected polynomial
/// 0xEDB88320, a byte at a time from a table made once.
fn crc32(bytes: &[u8]) -> u32 {
    const TABLE: [u32; 256] = {
        let mut table = [0u32; 256];
        let mut n = 0;
        while n < 256 {
            let mut c = n as u32;
            let mut k = 0;
            while k < 8 {
                c = if c & 1 == 1 { 0xEDB8_8320 ^ (c >> 1) } else { c >> 1 };
                k += 1;
            }
            table[n] = c;
            n += 1;
        }
        table
    };
    let mut crc = 0xFFFF_FFFFu32;
    for byte in bytes {
        crc = TABLE[((crc ^ u32::from(*byte)) & 0xFF) as usize] ^ (crc >> 8);
    }
    crc ^ 0xFFFF_FFFF
}

/// The files in an archive this module wrote, read back: for tests, and
/// for knowing an export's own earlier file. `None` for anything else.
pub fn read_stored(archive: &[u8]) -> Option<Vec<(String, Vec<u8>)>> {
    let mut files = Vec::new();
    let mut at = 0usize;
    let u16_at = |at: usize| -> Option<u16> { Some(u16::from_le_bytes(archive.get(at..at + 2)?.try_into().ok()?)) };
    let u32_at = |at: usize| -> Option<u32> { Some(u32::from_le_bytes(archive.get(at..at + 4)?.try_into().ok()?)) };
    while u32_at(at)? == 0x0403_4b50 {
        if u16_at(at + 8)? != 0 {
            return None;
        }
        let crc = u32_at(at + 14)?;
        let size = u32_at(at + 18)? as usize;
        let name_len = usize::from(u16_at(at + 26)?);
        let extra_len = usize::from(u16_at(at + 28)?);
        let name_at = at + 30;
        let data_at = name_at + name_len + extra_len;
        let name = String::from_utf8(archive.get(name_at..name_at + name_len)?.to_vec()).ok()?;
        let bytes = archive.get(data_at..data_at + size)?.to_vec();
        if crc32(&bytes) != crc {
            return None;
        }
        files.push((name, bytes));
        at = data_at + size;
    }
    Some(files)
}

/// The files in any zip archive, read through the directory at its end:
/// each stored or compressed with DEFLATE, the two ways nearly every
/// archive is written, and each checked against its checksum. `most`
/// bounds each file once read. (OUT-013)
pub fn read(archive: &[u8], most: usize) -> Result<Vec<(String, Vec<u8>)>, String> {
    let u16_at = |at: usize| -> Option<usize> {
        Some(usize::from(u16::from_le_bytes(
            archive.get(at..at + 2)?.try_into().ok()?,
        )))
    };
    let u32_at = |at: usize| -> Option<u32> { Some(u32::from_le_bytes(archive.get(at..at + 4)?.try_into().ok()?)) };
    let broken = || "it is not a zip archive, or it is cut short".to_string();
    // The end record is the last thing, followed by a comment of at most
    // 64 KB, so it is looked for backwards.
    let lowest = archive.len().saturating_sub(22 + 0xFFFF);
    let end = (lowest..archive.len().saturating_sub(21))
        .rev()
        .find(|&at| u32_at(at) == Some(0x0605_4b50))
        .ok_or_else(broken)?;
    let count = u16_at(end + 10).ok_or_else(broken)?;
    let mut at = u32_at(end + 16).ok_or_else(broken)? as usize;
    let mut files = Vec::with_capacity(count);
    for _ in 0..count {
        if u32_at(at) != Some(0x0201_4b50) {
            return Err(broken());
        }
        let field = |offset: usize| u16_at(at + offset).ok_or_else(broken);
        let method = field(10)?;
        let crc = u32_at(at + 16).ok_or_else(broken)?;
        let packed = u32_at(at + 20).ok_or_else(broken)? as usize;
        let (name_len, extra_len, comment_len) = (field(28)?, field(30)?, field(32)?);
        let local = u32_at(at + 42).ok_or_else(broken)? as usize;
        let name = archive.get(at + 46..at + 46 + name_len).ok_or_else(broken)?;
        let name = String::from_utf8_lossy(name).into_owned();
        at += 46 + name_len + extra_len + comment_len;

        // The file's own header has its own name and extra lengths.
        let data_at = local + 30 + u16_at(local + 26).ok_or_else(broken)? + u16_at(local + 28).ok_or_else(broken)?;
        let data = archive.get(data_at..data_at + packed).ok_or_else(broken)?;
        let bytes = match method {
            0 => data.to_vec(),
            8 => crate::inflate::inflate(data, most).map_err(|error| format!("{name} cannot be read: {error}"))?,
            _ => return Err(format!("{name} is compressed in a way storypnt cannot read")),
        };
        if crc32(&bytes) != crc {
            return Err(format!("{name} does not match its checksum"));
        }
        files.push((name, bytes));
    }
    Ok(files)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_checksum_is_zips() {
        assert_eq!(crc32(b""), 0);
        assert_eq!(crc32(b"123456789"), 0xCBF4_3926);
        assert_eq!(crc32(b"application/epub+zip"), 0x2CAB_616F);
    }

    #[test]
    fn what_is_stored_reads_back_whole_and_in_order() {
        let files: [(&str, &[u8]); 3] = [
            ("mimetype", b"application/epub+zip"),
            ("META-INF/container.xml", b"<?xml version=\"1.0\"?>"),
            ("OEBPS/caf\u{e9}.xhtml", "Caf\u{e9} \u{2014} at noon".as_bytes()),
        ];
        let archive = stored(&files, 1_796_479_389);
        // The first file's name begins at byte 30, as EPUB requires of
        // its mimetype.
        assert_eq!(&archive[30..38], b"mimetype");
        assert_eq!(&archive[38..58], b"application/epub+zip");
        let read = read_stored(&archive).unwrap();
        let names: Vec<&str> = read.iter().map(|(name, _)| name.as_str()).collect();
        assert_eq!(names, ["mimetype", "META-INF/container.xml", "OEBPS/caf\u{e9}.xhtml"]);
        assert_eq!(read[2].1, "Caf\u{e9} \u{2014} at noon".as_bytes());
        // The directory at the end counts three files.
        let end = &archive[archive.len() - 22..];
        assert_eq!(&end[..4], &0x0605_4b50u32.to_le_bytes());
        assert_eq!(u16::from_le_bytes([end[10], end[11]]), 3);
    }

    #[test]
    fn any_archive_reads_back_through_its_directory() {
        let files: [(&str, &[u8]); 2] = [("a.txt", b"low water"), ("b/c.xml", b"<c/>")];
        let archive = stored(&files, 1_796_479_389);
        let read = read(&archive, 1000).unwrap();
        assert_eq!(read[1], ("b/c.xml".to_string(), b"<c/>".to_vec()));
        assert!(super::read(&archive[..archive.len() - 30], 1000).is_err());
        assert!(super::read(b"not a zip", 1000).is_err());
    }

    #[test]
    fn a_time_is_kept_as_ms_dos_did() {
        // 2026-12-05 14:03:09: the seconds halved, the year from 1980.
        let (time, date) = dos_time(Civil::of(1_796_479_389));
        assert_eq!(time, 14 << 11 | 3 << 5 | 4);
        assert_eq!(date, 46 << 9 | 12 << 5 | 5);
    }
}
