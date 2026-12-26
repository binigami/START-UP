//! Check the Office package type without extracting or decoding any document content.
use std::{
    fs::File,
    io::{self, Read, Seek, SeekFrom},
};

fn u16le(b: &[u8], i: usize) -> u16 {
    u16::from_le_bytes([b[i], b[i + 1]])
}
fn u32le(b: &[u8], i: usize) -> u32 {
    u32::from_le_bytes([b[i], b[i + 1], b[i + 2], b[i + 3]])
}

fn u64le(b: &[u8], i: usize) -> u64 {
    u64::from_le_bytes([
        b[i],
        b[i + 1],
        b[i + 2],
        b[i + 3],
        b[i + 4],
        b[i + 5],
        b[i + 6],
        b[i + 7],
    ])
}

pub(super) fn matches(f: &mut File, format: &str, size: u64, header: &[u8]) -> io::Result<bool> {
    if matches!(format, "odt" | "odp") {
        // OpenDocument's first entry is 'mimetype', stored without compression.
        let mime = if format == "odt" {
            b"application/vnd.oasis.opendocument.text".as_slice()
        } else {
            b"application/vnd.oasis.opendocument.presentation".as_slice()
        };
        if header.len() < 30 || u16le(header, 8) != 0 {
            return Ok(false);
        }
        let n = usize::from(u16le(header, 26));
        let start = 30 + n + usize::from(u16le(header, 28));
        return Ok(header.get(30..30 + n) == Some(b"mimetype")
            && header.get(start..start + mime.len()) == Some(mime)
            && u32le(header, 22) == mime.len() as u32);
    }
    if !matches!(format, "docx" | "pptx" | "xlsx") {
        return Ok(true);
    }
    let Some((pos, n, _count)) = central_info(f, size)? else {
        return Ok(false);
    };
    let mut index = vec![0; n as usize];
    f.seek(SeekFrom::Start(pos))?;
    f.read_exact(&mut index)?;
    let main = if format == "xlsx" {
        b"xl/workbook.xml".as_slice()
    } else if format == "docx" {
        b"word/document.xml".as_slice()
    } else {
        b"ppt/presentation.xml".as_slice()
    };
    let (mut j, mut content, mut expected) = (0, false, false);
    while j + 46 <= index.len() && index[j..].starts_with(b"PK\x01\x02") {
        let n = usize::from(u16le(&index, j + 28));
        let extra = usize::from(u16le(&index, j + 30));
        let comment = usize::from(u16le(&index, j + 32));
        let Some(name) = index.get(j + 46..j + 46 + n) else {
            return Ok(false);
        };
        let norm = name.strip_prefix(b"/").unwrap_or(name);
        content |= norm.eq_ignore_ascii_case(b"[Content_Types].xml");
        expected |= norm.eq_ignore_ascii_case(main);
        if content && expected {
            return Ok(true);
        }
        j += 46 + n + extra + comment;
    }
    Ok(false)
}

/// Read bounded classic EOCD or ZIP64 EOCD metadata (PowerPoint and modern OOXML
/// writers may emit ZIP64 records even for small archives).
pub(super) fn central_info(f: &mut File, size: u64) -> io::Result<Option<(u64, u64, usize)>> {
    // EOCD + maximum comment; only the metadata directory is ever loaded.
    let len = size.min(22 + 65535) as usize;
    if len < 22 {
        return Ok(None);
    }
    let mut tail = vec![0; len];
    f.seek(SeekFrom::Start(size - len as u64))?;
    f.read_exact(&mut tail)?;
    let Some(end) = (0..=len - 22).rev().find(|&i| {
        tail[i..].starts_with(b"PK\x05\x06") && i + 22 + usize::from(u16le(&tail, i + 20)) == len
    }) else {
        return Ok(None);
    };
    let eocd_offset = size - len as u64 + end as u64;
    let b = &tail[end..];
    let disk = u16le(b, 4);
    let cd_disk = u16le(b, 6);
    let entries_disk = u16le(b, 8);
    let entries_total = u16le(b, 10);
    let n32 = u32le(b, 12);
    let pos32 = u32le(b, 16);

    let needs_zip64 = disk == u16::MAX
        || cd_disk == u16::MAX
        || entries_disk == u16::MAX
        || entries_total == u16::MAX
        || n32 == u32::MAX
        || pos32 == u32::MAX;

    if needs_zip64 {
        if eocd_offset < 20 {
            return Ok(None);
        }
        let mut loc = [0u8; 20];
        f.seek(SeekFrom::Start(eocd_offset - 20))?;
        f.read_exact(&mut loc)?;
        if !loc.starts_with(b"PK\x06\x07") {
            return Ok(None);
        }
        let loc_disk = u32le(&loc, 4);
        let z64_offset = u64le(&loc, 8);
        let total_disks = u32le(&loc, 16);
        if loc_disk != 0 || total_disks > 1 || z64_offset.checked_add(56).is_none_or(|e| e > eocd_offset - 20) {
            return Ok(None);
        }
        let mut z64 = [0u8; 56];
        f.seek(SeekFrom::Start(z64_offset))?;
        f.read_exact(&mut z64)?;
        if !z64.starts_with(b"PK\x06\x06") {
            return Ok(None);
        }
        let z_disk = u32le(&z64, 16);
        let z_cd_disk = u32le(&z64, 20);
        let z_entries_disk = u64le(&z64, 24);
        let z_entries_total = u64le(&z64, 32);
        let z_n = u64le(&z64, 40);
        let z_pos = u64le(&z64, 48);
        if z_disk != 0
            || z_cd_disk != 0
            || z_entries_disk != z_entries_total
            || z_entries_total > 16_000
            || z_n > 8 * 1024 * 1024
            || z_pos.checked_add(z_n).is_none_or(|e| e > z64_offset)
        {
            return Ok(None);
        }
        return Ok(Some((z_pos, z_n, z_entries_total as usize)));
    }

    let pos = u64::from(pos32);
    let n = u64::from(n32);
    if disk != 0
        || cd_disk != 0
        || entries_disk != entries_total
        || usize::from(entries_total) > 16_000
        || n > 8 * 1024 * 1024
        || pos.checked_add(n).is_none_or(|e| e > eocd_offset)
    {
        return Ok(None);
    }
    Ok(Some((pos, n, usize::from(entries_total))))
}

#[cfg(test)]
mod tests {
    use super::*;
    fn sample(names: &[&[u8]]) -> Vec<u8> {
        let mut data = vec![];
        let mut cd = vec![];
        for name in names {
            let mut entry = [0; 30];
            entry[..4].copy_from_slice(b"PK\x03\x04");
            entry[26..28].copy_from_slice(&(name.len() as u16).to_le_bytes());
            let mut c = [0; 46];
            c[..4].copy_from_slice(b"PK\x01\x02");
            c[28..30].copy_from_slice(&(name.len() as u16).to_le_bytes());
            c[42..46].copy_from_slice(&(data.len() as u32).to_le_bytes());
            cd.extend(c);
            cd.extend_from_slice(name);
            data.extend(entry);
            data.extend_from_slice(name);
        }
        let mut end = [0; 22];
        end[..4].copy_from_slice(b"PK\x05\x06");
        end[12..16].copy_from_slice(&(cd.len() as u32).to_le_bytes());
        end[16..20].copy_from_slice(&(data.len() as u32).to_le_bytes());
        data.extend(cd);
        data.extend(end);
        data
    }
    #[test]
    fn word_slides_and_generic_zip_do_not_masquerade_as_each_other() {
        use std::io::Write;
        for (name, good) in [
            (b"word/document.xml".as_slice(), true),
            (b"ppt/presentation.xml".as_slice(), false),
            (b"other.txt".as_slice(), false),
        ] {
            let bytes = sample(&[b"[Content_Types].xml", name]);
            let mut f = tempfile::tempfile().unwrap();
            f.write_all(&bytes).unwrap();
            assert_eq!(
                matches(&mut f, "docx", bytes.len() as u64, &bytes).unwrap(),
                good
            );
        }
    }

    #[test]
    fn zip64_eocd_and_case_insensitive_opc_names_match() {
        use std::io::Write;
        let names: &[&[u8]] = &[b"[content_types].XML", b"PPT/Presentation.xml"];
        let mut data = vec![];
        let mut cd = vec![];
        for name in names {
            let mut entry = [0u8; 30];
            entry[..4].copy_from_slice(b"PK\x03\x04");
            // Data descriptor flag bit 3
            entry[6..8].copy_from_slice(&0x0008u16.to_le_bytes());
            entry[26..28].copy_from_slice(&(name.len() as u16).to_le_bytes());
            let mut c = [0u8; 46];
            c[..4].copy_from_slice(b"PK\x01\x02");
            c[6..8].copy_from_slice(&0x0008u16.to_le_bytes());
            c[28..30].copy_from_slice(&(name.len() as u16).to_le_bytes());
            c[42..46].copy_from_slice(&(data.len() as u32).to_le_bytes());
            cd.extend(c);
            cd.extend_from_slice(name);
            data.extend(entry);
            data.extend_from_slice(name);
            data.extend_from_slice(b"PK\x07\x08\0\0\0\0\0\0\0\0\0\0\0\0");
        }
        let cd_offset = data.len() as u64;
        let cd_size = cd.len() as u64;
        data.extend(cd);
        let z64_offset = data.len() as u64;
        let mut z64 = [0u8; 56];
        z64[..4].copy_from_slice(b"PK\x06\x06");
        z64[4..12].copy_from_slice(&44u64.to_le_bytes());
        z64[24..32].copy_from_slice(&(names.len() as u64).to_le_bytes());
        z64[32..40].copy_from_slice(&(names.len() as u64).to_le_bytes());
        z64[40..48].copy_from_slice(&cd_size.to_le_bytes());
        z64[48..56].copy_from_slice(&cd_offset.to_le_bytes());
        data.extend(z64);
        let mut loc = [0u8; 20];
        loc[..4].copy_from_slice(b"PK\x06\x07");
        loc[8..16].copy_from_slice(&z64_offset.to_le_bytes());
        loc[16..20].copy_from_slice(&1u32.to_le_bytes());
        data.extend(loc);
        let mut end = [0u8; 22];
        end[..4].copy_from_slice(b"PK\x05\x06");
        end[8..10].copy_from_slice(&u16::MAX.to_le_bytes());
        end[10..12].copy_from_slice(&u16::MAX.to_le_bytes());
        end[12..16].copy_from_slice(&u32::MAX.to_le_bytes());
        end[16..20].copy_from_slice(&u32::MAX.to_le_bytes());
        data.extend(end);
        let mut f = tempfile::tempfile().unwrap();
        f.write_all(&data).unwrap();
        assert!(matches(&mut f, "pptx", data.len() as u64, &data).unwrap());
    }
}
