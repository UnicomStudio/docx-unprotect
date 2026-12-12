use std::io::{self, Cursor, Read, Seek, SeekFrom, Write};

use super::{ProcessOptions, TransformedDocument};

pub(super) const SIGNATURE: &[u8] = b"\xd0\xcf\x11\xe0\xa1\xb1\x1a\xe1";

const TRACK_REVISIONS: u8 = 0x80; // DopBase.fRevMarking
const LOCK_COMMENTS: u8 = 0x10; // DopBase.fLockAtn
const LOCK_FORMS: u8 = 0x02; // DopBase.fProtEnabled
const LOCK_REVISIONS: u8 = 0x40; // DopBase.fLockRev
const ENFORCE_STYLE_LOCK: u8 = 0x20; // Dop2003.fStyleLockEnforced
const ENFORCE_PROTECTION: u8 = 0x08; // Dop2003.fEnforceDocProt
const DOP_BASE_LEN: u32 = 84;
const DOP_2003_LEN: u32 = 616;

// All writes are fixed-length updates to the DOP in the selected Table stream.
pub(super) fn transform(
    mut data: Vec<u8>,
    options: ProcessOptions,
) -> Result<TransformedDocument, String> {
    let (removed, untracked) =
        edit(&mut data, options).map_err(|error| format!("无法处理旧版 DOC：{error}"))?;
    Ok(TransformedDocument {
        data: (!options.check_only && (removed > 0 || untracked > 0)).then_some(data),
        removed,
        untracked,
    })
}

fn edit(data: &mut [u8], options: ProcessOptions) -> io::Result<(usize, usize)> {
    let mut file = cfb::CompoundFile::open(Cursor::new(data))?;
    if file.is_stream("/EncryptedPackage") {
        return Err(invalid("文档设置了打开密码，请先用密码解密"));
    }
    let (table_name, offset, length) = {
        let mut fib = file.open_stream("/WordDocument")?;
        read_dop_location(&mut fib)?
    };
    let mut table = file.open_stream(table_name)?;
    if length < DOP_BASE_LEN || u64::from(offset) + u64::from(length) > table.len() {
        return Err(invalid("文档设置的位置或长度无效"));
    }

    let mut dop = [0u8; DOP_2003_LEN as usize];
    let settings = &mut dop[..length.min(DOP_2003_LEN) as usize];
    table.seek(SeekFrom::Start(offset.into()))?;
    table.read_exact(settings)?;

    let has_extended_settings = length >= DOP_2003_LEN;
    let protected = settings[6] & LOCK_COMMENTS != 0
        || settings[7] & (LOCK_FORMS | LOCK_REVISIONS) != 0
        || (has_extended_settings
            && (settings[594] & ENFORCE_STYLE_LOCK != 0
                || settings[598] & ENFORCE_PROTECTION != 0));
    let untrack = !options.check_only && options.also_untrack && settings[5] & TRACK_REVISIONS != 0;
    let removed = usize::from(protected);
    let untracked = usize::from(untrack);
    if options.check_only || (!protected && !untrack) {
        return Ok((removed, untracked));
    }

    if protected {
        settings[6] &= !LOCK_COMMENTS;
        if settings[7] & LOCK_FORMS != 0 {
            settings[5] &= !0x20; // fFormNoFields must be clear when form protection is off.
            settings[7] &= !0x04; // fDispFormFldSel applies only to form protection.
        }
        settings[7] &= !(LOCK_FORMS | LOCK_REVISIONS);
        settings[78..82].fill(0); // DopBase.lKeyProtDoc
        if has_extended_settings {
            settings[594] &= !ENFORCE_STYLE_LOCK;
            settings[598] &= !ENFORCE_PROTECTION;
        }
    }
    if untrack {
        settings[5] &= !TRACK_REVISIONS;
    }
    table.seek(SeekFrom::Start(offset.into()))?;
    table.write_all(settings)?;
    table.flush()?;
    Ok((removed, untracked))
}

fn read_dop_location(fib: &mut (impl Read + Seek)) -> io::Result<(&'static str, u32, u32)> {
    let mut base = [0; 32];
    fib.read_exact(&mut base)?;
    if u16::from_le_bytes([base[0], base[1]]) != 0xa5ec
        || u16::from_le_bytes([base[2], base[3]]) < 0x00c1
    {
        return Err(invalid("仅支持 Word 97 及更新版本的二进制 DOC 格式"));
    }
    let flags = u16::from_le_bytes([base[10], base[11]]);
    if flags & 0x0100 != 0 {
        return Err(invalid("文档设置了打开密码，请先用密码解密"));
    }
    if flags & 0x0800 != 0 {
        return Err(invalid(
            "文档设置了写入保留密码，请先在 Word 中解除后再处理",
        ));
    }
    let table = if flags & 0x0200 == 0 {
        "/0Table"
    } else {
        "/1Table"
    };

    // Skip FibRgW and FibRgLw by their declared word counts. fcDop/lcbDop
    // is the 32nd pair in the following FibRgFcLcb97 table.
    let read_count = |fib: &mut _| -> io::Result<u16> {
        let mut bytes = [0; 2];
        Read::read_exact(fib, &mut bytes)?;
        Ok(u16::from_le_bytes(bytes))
    };
    let words = read_count(fib)?;
    fib.seek(SeekFrom::Current(i64::from(words) * 2))?;
    let longs = read_count(fib)?;
    fib.seek(SeekFrom::Current(i64::from(longs) * 4))?;
    if read_count(fib)? <= 31 {
        return Err(invalid("找不到 DOC 文档设置"));
    }
    fib.seek(SeekFrom::Current(31 * 8))?;
    let mut pair = [0; 8];
    fib.read_exact(&mut pair)?;
    let offset = u32::from_le_bytes([pair[0], pair[1], pair[2], pair[3]]);
    let length = u32::from_le_bytes([pair[4], pair[5], pair[6], pair[7]]);
    Ok((table, offset, length))
}

fn invalid(message: &'static str) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, message)
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    pub(crate) fn fixture(use_table_one: bool, fib_flags: u16, mut table: Vec<u8>) -> Vec<u8> {
        const DOP_OFFSET: usize = 20;
        let mut fib = vec![0; 512];
        fib[0..2].copy_from_slice(&0xa5ecu16.to_le_bytes());
        fib[2..4].copy_from_slice(&0x00c1u16.to_le_bytes());
        let flags = fib_flags | if use_table_one { 0x0200 } else { 0 };
        fib[10..12].copy_from_slice(&flags.to_le_bytes());
        fib[32..34].copy_from_slice(&14u16.to_le_bytes());
        fib[62..64].copy_from_slice(&22u16.to_le_bytes());
        fib[152..154].copy_from_slice(&32u16.to_le_bytes());
        fib[402..406].copy_from_slice(&(DOP_OFFSET as u32).to_le_bytes());
        fib[406..410].copy_from_slice(&(table.len() as u32).to_le_bytes());
        fib.extend_from_slice(b"main text, structured content and revision data");
        table.splice(..0, [0x37; DOP_OFFSET]);
        table.extend_from_slice(b"other table data");

        let mut doc = cfb::CompoundFile::create(Cursor::new(Vec::new())).unwrap();
        let target = if use_table_one { "/1Table" } else { "/0Table" };
        for (name, bytes) in [
            ("/WordDocument", fib.as_slice()),
            (target, table.as_slice()),
            ("/Data", b"media and embedded objects".as_slice()),
        ] {
            let mut stream = doc.create_stream(name).unwrap();
            stream.write_all(bytes).unwrap();
            stream.flush().unwrap();
        }
        doc.into_inner().into_inner()
    }

    fn options(check_only: bool, also_untrack: bool) -> ProcessOptions {
        ProcessOptions {
            check_only,
            also_untrack,
        }
    }

    #[test]
    fn edits_only_the_doc_protection_fields_and_optional_tracking() {
        let mut dop = vec![0; DOP_2003_LEN as usize];
        dop[5] = TRACK_REVISIONS | 0x08;
        dop[6] = LOCK_COMMENTS | 0x20;
        dop[7] = 0x98;
        dop[78..82].copy_from_slice(&[1, 2, 3, 4]);
        dop[594] = ENFORCE_STYLE_LOCK | 0x02;
        dop[598] = ENFORCE_PROTECTION | 0x30;
        let original = fixture(true, 0, dop.clone());

        let detected = transform(original.clone(), options(true, true)).unwrap();
        assert_eq!((detected.removed, detected.untracked), (1, 0));
        assert!(detected.data.is_none());

        let result = transform(original.clone(), options(false, false)).unwrap();
        assert_eq!((result.removed, result.untracked), (1, 0));
        dop[6] = 0x20;
        dop[78..82].fill(0);
        dop[594] = 0x02;
        dop[598] = 0x30;
        let unlocked = result.data.unwrap();
        assert_eq!(unlocked, fixture(true, 0, dop.clone()));

        let result = transform(unlocked, options(false, true)).unwrap();
        assert_eq!((result.removed, result.untracked), (0, 1));
        dop[5] = 0x08;
        assert_eq!(result.data.unwrap(), fixture(true, 0, dop));
    }

    #[test]
    fn handles_both_legacy_modes_and_rejects_invalid_settings() {
        let mut dop = vec![0; DOP_BASE_LEN as usize];
        dop[5] = 0x20; // fFormNoFields
        dop[7] = LOCK_FORMS | 0x04;
        let result = transform(fixture(false, 0, dop.clone()), options(false, false)).unwrap();
        assert_eq!(result.data.unwrap(), fixture(false, 0, vec![0; 84]));

        dop[5] = TRACK_REVISIONS;
        dop[7] = LOCK_REVISIONS;
        let result = transform(fixture(false, 0, dop), options(false, true)).unwrap();
        assert_eq!((result.removed, result.untracked), (1, 1));
        assert_eq!(result.data.unwrap(), fixture(false, 0, vec![0; 84]));
        assert!(
            transform(fixture(false, 0, vec![0; 84]), options(false, false))
                .unwrap()
                .data
                .is_none()
        );

        for (flags, expected) in [(0x0100, "打开密码"), (0x0800, "写入保留密码")] {
            let error = transform(fixture(false, flags, vec![0; 84]), options(true, false))
                .err()
                .unwrap();
            assert!(error.contains(expected));
        }
        assert!(transform(fixture(false, 0, vec![0; 20]), options(true, false)).is_err());
    }
}
