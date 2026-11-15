use std::collections::BTreeMap;

use super::BackupResult;

const HEADER: &[u8] = b"\xac\xed\x00\x05\x73\x72\x00\x11java.util.HashMap\x05\x07\xda\xc1\xc3\x16\x60\xd1\x03\x00\x02F\x00\x0aloadFactorI\x00\x09threshold\x78\x70";

pub fn encode(entries: &BTreeMap<String, String>) -> BackupResult<Vec<u8>> {
    let mut output = HEADER.to_vec();
    output.extend_from_slice(&0.75_f32.to_be_bytes());
    output.extend_from_slice(&12_u32.to_be_bytes());
    output.extend_from_slice(&[0x77, 8]);
    output.extend_from_slice(&16_u32.to_be_bytes());
    output.extend_from_slice(&(entries.len() as u32).to_be_bytes());
    for (key, value) in entries {
        write_string(&mut output, key)?;
        write_string(&mut output, value)?;
    }
    output.push(0x78);
    Ok(output)
}

// Read only the String-to-String HashMap used by FreeOTP, never arbitrary Java objects.
pub fn decode(input: &[u8]) -> BackupResult<BTreeMap<String, String>> {
    let mut reader = Reader {
        input,
        offset: 0,
        strings: Vec::new(),
        decoded_size: 0,
    };
    if reader.take(HEADER.len())? != HEADER {
        return Err("Unsupported FreeOTP backup format.".into());
    }
    reader.take(8)?;
    if reader.take(2)? != [0x77, 8] {
        return Err("Invalid backup map.".into());
    }
    reader.take(4)?;
    let count = u32::from_be_bytes(reader.take(4)?.try_into()?) as usize;
    if count > 20_001 {
        return Err("The backup contains too many entries.".into());
    }
    let mut entries = BTreeMap::new();
    for _ in 0..count {
        let key = reader.string()?;
        let value = reader.string()?;
        if entries.insert(key, value).is_some() {
            return Err("Duplicate backup entry.".into());
        }
    }
    if reader.take(1)? != [0x78] || reader.offset != input.len() {
        return Err("Invalid backup ending.".into());
    }
    Ok(entries)
}

fn write_string(output: &mut Vec<u8>, value: &str) -> BackupResult<()> {
    let mut encoded = Vec::new();
    for unit in value.encode_utf16() {
        match unit {
            1..=0x7f => encoded.push(unit as u8),
            0..=0x7ff => {
                encoded.extend_from_slice(&[0xc0 | (unit >> 6) as u8, 0x80 | (unit & 0x3f) as u8])
            }
            _ => encoded.extend_from_slice(&[
                0xe0 | (unit >> 12) as u8,
                0x80 | ((unit >> 6) & 0x3f) as u8,
                0x80 | (unit & 0x3f) as u8,
            ]),
        }
    }
    if encoded.len() <= u16::MAX as usize {
        output.push(0x74);
        output.extend_from_slice(&(encoded.len() as u16).to_be_bytes());
    } else {
        output.push(0x7c);
        output.extend_from_slice(&(encoded.len() as u64).to_be_bytes());
    }
    output.extend(encoded);
    Ok(())
}

struct Reader<'a> {
    input: &'a [u8],
    offset: usize,
    strings: Vec<String>,
    decoded_size: usize,
}

impl<'a> Reader<'a> {
    fn take(&mut self, count: usize) -> BackupResult<&'a [u8]> {
        let end = self
            .offset
            .checked_add(count)
            .ok_or("Invalid backup length.")?;
        let bytes = self
            .input
            .get(self.offset..end)
            .ok_or("The backup is truncated.")?;
        self.offset = end;
        Ok(bytes)
    }

    fn string(&mut self) -> BackupResult<String> {
        let marker = self.take(1)?[0];
        if marker == 0x71 {
            let handle = u32::from_be_bytes(self.take(4)?.try_into()?);
            let index = handle
                .checked_sub(0x7e0002)
                .ok_or("Invalid string reference.")?;
            let value = self
                .strings
                .get(index as usize)
                .ok_or("Invalid string reference.")?;
            self.decoded_size += value.len();
            if self.decoded_size > super::MAX_FILE_SIZE {
                return Err("The decoded backup is too large.".into());
            }
            return Ok(value.clone());
        }
        let size = match marker {
            0x74 => u16::from_be_bytes(self.take(2)?.try_into()?) as usize,
            0x7c => usize::try_from(u64::from_be_bytes(self.take(8)?.try_into()?))?,
            _ => return Err("Unsupported object in backup; expected text.".into()),
        };
        let bytes = self.take(size)?;
        let mut units = Vec::new();
        let mut index = 0;
        while index < bytes.len() {
            let first = bytes[index];
            let (unit, length) = match first {
                1..=0x7f => (u16::from(first), 1),
                0xc0..=0xdf => {
                    let next = *bytes.get(index + 1).ok_or("Invalid backup text.")?;
                    if next & 0xc0 != 0x80 {
                        return Err("Invalid backup text.".into());
                    }
                    (
                        ((u16::from(first) & 0x1f) << 6) | (u16::from(next) & 0x3f),
                        2,
                    )
                }
                0xe0..=0xef => {
                    let next = bytes
                        .get(index + 1..index + 3)
                        .ok_or("Invalid backup text.")?;
                    if next.iter().any(|byte| byte & 0xc0 != 0x80) {
                        return Err("Invalid backup text.".into());
                    }
                    (
                        ((u16::from(first) & 15) << 12)
                            | ((u16::from(next[0]) & 63) << 6)
                            | (u16::from(next[1]) & 63),
                        3,
                    )
                }
                _ => return Err("Invalid backup text.".into()),
            };
            units.push(unit);
            index += length;
        }
        let value = String::from_utf16(&units).map_err(|_| "Invalid backup text.")?;
        self.decoded_size += value.len();
        if self.decoded_size > super::MAX_FILE_SIZE {
            return Err("The decoded backup is too large.".into());
        }
        self.strings.push(value.clone());
        Ok(value)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_modified_utf8_and_long_strings() {
        let entries = BTreeMap::from([
            ("nul\0and🔐".into(), "ü".repeat(40_000)),
            ("second".into(), "value".into()),
        ]);
        let bytes = encode(&entries).unwrap();
        assert_eq!(decode(&bytes).unwrap(), entries);
        assert!(decode(&bytes[..bytes.len() - 1]).is_err());
    }

    #[test]
    fn reads_java_string_references() {
        let entries = BTreeMap::from([("same".into(), "same".into())]);
        let mut bytes = encode(&entries).unwrap();
        bytes.truncate(HEADER.len() + 18 + 3 + 4);
        bytes.extend_from_slice(&[0x71, 0, 0x7e, 0, 2, 0x78]);
        assert_eq!(decode(&bytes).unwrap(), entries);
        let reference = bytes.len() - 2;
        bytes[reference] = 0xff;
        assert!(decode(&bytes).is_err());
    }

    #[test]
    fn rejects_truncated_and_unexpected_objects() {
        let entries = BTreeMap::from([("key".into(), "value".into())]);
        let bytes = encode(&entries).unwrap();
        for length in 0..bytes.len() {
            assert!(decode(&bytes[..length]).is_err());
        }
        let mut invalid = bytes;
        invalid[HEADER.len() + 18] = 0x73;
        assert!(decode(&invalid).is_err());
    }
}
