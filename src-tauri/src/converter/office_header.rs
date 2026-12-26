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
        content |= name == b"[Content_Types].xml";
        expected |= name == main;
        if content && expected {
            return Ok(true);
        }
        j += 46 + n + extra + comment;
    }
    Ok(false)
}

/// Read bounded classic EOCD metadata. ZIP64/multidisk output from the local
/// document engine is refused rather than trusting unbounded directory counts.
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
    let b = &tail[end..];
    let pos = u64::from(u32le(b, 16));
    let n = u64::from(u32le(b, 12));
    if u16le(b, 4) != 0
        || u16le(b, 6) != 0
        || u16le(b, 8) != u16le(b, 10)
        || u16le(b, 10) == u16::MAX
        || n > 8 * 1024 * 1024
        || pos + n > size - len as u64 + end as u64
    {
        return Ok(None);
    }
    Ok(Some((pos, n, usize::from(u16le(b, 10)))))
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
}
