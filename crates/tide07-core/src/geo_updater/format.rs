use super::MMDB_METADATA_MARKER;

fn take<'a>(data: &mut &'a [u8], len: usize) -> Option<&'a [u8]> {
    let (head, rest) = data.split_at_checked(len)?;
    *data = rest;
    Some(head)
}
fn byte(data: &mut &[u8]) -> Option<u8> {
    Some(take(data, 1)?[0])
}

fn number(data: &mut &[u8], size: usize) -> Option<usize> {
    if size > 4 {
        return None;
    }
    Some(
        take(data, size)?
            .iter()
            .fold(0, |n, &b| n * 256 + b as usize),
    )
}

// Decode the bounded metadata map, including nested description/language
// containers. Pointers may occur in the language list, never follow them.
fn header(data: &mut &[u8]) -> Option<(u8, usize)> {
    let control = byte(data)?;
    let mut kind = control >> 5;
    if kind == 0 {
        kind = byte(data)?.checked_add(7)?;
    }
    if kind == 1 {
        return Some((kind, ((control >> 3) & 3) as usize + 1));
    }
    let size = match control & 31 {
        29 => 29 + number(data, 1)?,
        30 => 285 + number(data, 2)?,
        31 => 65821 + number(data, 3)?,
        n => n as usize,
    };
    Some((kind, size))
}
fn string<'a>(data: &mut &'a [u8]) -> Option<&'a str> {
    let (2, size) = header(data)? else {
        return None;
    };
    std::str::from_utf8(take(data, size)?).ok()
}
fn skip(data: &mut &[u8], depth: u8) -> Option<()> {
    if depth == 0 {
        return None;
    }
    let (kind, size) = header(data)?;
    match kind {
        7 | 11 => {
            for _ in 0..size {
                if kind == 7 {
                    string(data)?;
                }
                skip(data, depth - 1)?;
            }
        }
        1..=6 | 8..=10 | 15 => {
            take(data, size)?;
        }
        14 if size <= 1 => (),
        _ => return None,
    }
    Some(())
}

pub(super) fn mmdb(bytes: &[u8]) -> Option<()> {
    let start = bytes.len().saturating_sub(128 * 1024);
    let marker = start
        + bytes[start..]
            .windows(MMDB_METADATA_MARKER.len())
            .rposition(|w| w == MMDB_METADATA_MARKER)?;
    let mut data = &bytes[marker + MMDB_METADATA_MARKER.len()..];
    let (7, count) = header(&mut data)? else {
        return None;
    };
    let (mut nodes, mut bits, mut country, mut major, mut ip) = (0, 0, false, 0, 0);
    let mut keys = std::collections::HashSet::new();
    for _ in 0..count {
        let key = string(&mut data)?;
        if !keys.insert(key) {
            return None;
        }
        match key {
            "database_type" => {
                country = string(&mut data)?.to_ascii_lowercase().contains("country")
            }
            "node_count" | "record_size" | "binary_format_major_version" | "ip_version" => {
                let (kind, n) = header(&mut data)?;
                if kind != if key == "node_count" { 6 } else { 5 } {
                    return None;
                }
                let val = number(&mut data, n)?;
                match key {
                    "node_count" => nodes = val,
                    "record_size" => bits = val,
                    "ip_version" => ip = val,
                    _ => major = val,
                }
            }
            _ => skip(&mut data, 4)?,
        }
    }
    if !data.is_empty()
        || !country
        || major != 2
        || !matches!(ip, 4 | 6)
        || nodes == 0
        || !matches!(bits, 24 | 28 | 32)
    {
        return None;
    }
    let tree = nodes.checked_mul(bits / 4)?;
    let section = bytes.get(tree..marker)?;
    if section.len() <= 16 || section[..16] != [0; 16] {
        return None;
    }
    // A child is a node, the empty sentinel, or an offset beyond the separator.
    let mut has_data = false;
    for node in bytes[..tree].chunks_exact(bits / 4) {
        let mut buf = [0u8; 8];
        buf[8 - node.len()..].copy_from_slice(node);
        let pair = u64::from_be_bytes(buf);
        let right = pair & ((1u64 << bits) - 1);
        let left = if bits == 28 {
            ((pair >> 4) & 0x0f000000) | pair >> 32
        } else {
            pair >> bits
        };
        for child in [left as usize, right as usize] {
            if child > nodes {
                if !(16..section.len()).contains(&(child - nodes)) {
                    return None;
                }
                has_data = true;
            }
        }
    }
    has_data.then_some(())
}

fn varint(data: &mut &[u8]) -> Option<u64> {
    let mut value = 0;
    for shift in (0..=63).step_by(7) {
        let b = byte(data)?;
        if shift == 63 && b > 1 {
            return None;
        }
        value |= u64::from(b & 127) << shift;
        if b < 128 {
            return Some(value);
        }
    }
    None
}
fn field<'a>(data: &mut &'a [u8]) -> Option<&'a [u8]> {
    let len = usize::try_from(varint(data)?).ok()?;
    take(data, len)
}
fn text<'a>(data: &mut &'a [u8]) -> Option<&'a str> {
    let s = std::str::from_utf8(field(data)?).ok()?;
    (!s.trim().is_empty() && !s.contains('\0')).then_some(s)
}
fn attribute(mut data: &[u8]) -> Option<()> {
    let mut key = false;
    while !data.is_empty() {
        match varint(&mut data)? {
            10 => {
                text(&mut data)?;
                key = true;
            }
            16 | 24 => {
                varint(&mut data)?;
            }
            _ => return None,
        }
    }
    key.then_some(())
}
fn domain(mut data: &[u8]) -> Option<()> {
    let mut value = false;
    while !data.is_empty() {
        match varint(&mut data)? {
            8 if varint(&mut data)? <= 3 => (),
            18 if !value => {
                text(&mut data)?;
                value = true;
            }
            26 => attribute(field(&mut data)?)?,
            _ => return None,
        }
    }
    value.then_some(())
}
pub(super) fn geosite(mut data: &[u8]) -> Option<()> {
    let (mut cn, mut private) = (false, false);
    while !data.is_empty() {
        if varint(&mut data)? != 10 {
            return None;
        }
        let mut site = field(&mut data)?;
        let mut code = None;
        let mut populated = false;
        while !site.is_empty() {
            match varint(&mut site)? {
                10 if code.is_none() => code = Some(text(&mut site)?),
                18 => {
                    domain(field(&mut site)?)?;
                    populated = true;
                }
                _ => return None,
            }
        }
        let name = code?;
        cn |= populated && name.eq_ignore_ascii_case("CN");
        private |= populated && name.eq_ignore_ascii_case("PRIVATE");
    }
    (cn && private).then_some(())
}
