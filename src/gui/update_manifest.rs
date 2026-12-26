//! Verify the exact signed release record and the locked installer before launch.
use core::{ffi::c_void, ptr::null_mut};

pub(crate) const MAX_BYTES: u64 = 67_108_864;
pub(crate) const MAX_MANIFEST: usize = 512;
const MIN_BYTES: u64 = 65_536;
const CURRENT_VERSION: &[u8] = env!("CARGO_PKG_VERSION").as_bytes();
const PUBLIC_KEY: &[u8; 72] = include_bytes!("../../resources/update-public-key.bin");

type Handle = *mut c_void;
// Windows 10+ CNG algorithm pseudo-handles from bcrypt.h. They are never closed.
const BCRYPT_SHA256_ALG_HANDLE: Handle = 0x41usize as Handle;
const BCRYPT_ECDSA_P256_ALG_HANDLE: Handle = 0x2e1usize as Handle;
const ECC_PUBLIC_BLOB: [u16; 14] = crate::utf16("ECCPUBLICBLOB");

#[link(name = "bcrypt")]
extern "system" {
    fn BCryptCreateHash(
        alg: Handle,
        hash: *mut Handle,
        object: *mut u8,
        object_len: u32,
        secret: *mut u8,
        secret_len: u32,
        flags: u32,
    ) -> i32;
    fn BCryptHashData(hash: Handle, data: *const u8, len: u32, flags: u32) -> i32;
    fn BCryptFinishHash(hash: Handle, out: *mut u8, len: u32, flags: u32) -> i32;
    fn BCryptDestroyHash(hash: Handle) -> i32;
    fn BCryptImportKeyPair(
        alg: Handle,
        import_key: Handle,
        kind: *const u16,
        key: *mut Handle,
        blob: *const u8,
        len: u32,
        flags: u32,
    ) -> i32;
    fn BCryptVerifySignature(
        key: Handle,
        padding: *mut c_void,
        digest: *const u8,
        digest_len: u32,
        signature: *const u8,
        signature_len: u32,
        flags: u32,
    ) -> i32;
    fn BCryptDestroyKey(key: Handle) -> i32;
}

struct Sha256(Handle);

impl Sha256 {
    fn new() -> Option<Self> {
        let mut hash = null_mut();
        let alg = BCRYPT_SHA256_ALG_HANDLE;
        let status = unsafe { BCryptCreateHash(alg, &mut hash, null_mut(), 0, null_mut(), 0, 0) };
        (status == 0).then(|| Self(hash))
    }

    fn update(&mut self, data: &[u8]) -> bool {
        let Ok(len) = u32::try_from(data.len()) else {
            return false;
        };
        unsafe { BCryptHashData(self.0, data.as_ptr(), len, 0) == 0 }
    }

    fn finish(self) -> Option<[u8; 32]> {
        let mut digest = [0; 32];
        let status = unsafe { BCryptFinishHash(self.0, digest.as_mut_ptr(), 32, 0) };
        (status == 0).then_some(digest)
    }
}

impl Drop for Sha256 {
    fn drop(&mut self) {
        unsafe { BCryptDestroyHash(self.0) };
    }
}

fn valid_signature(blob: &[u8; 72], message: &[u8], signature: &[u8; 64]) -> bool {
    let Some(mut hash) = Sha256::new() else {
        return false;
    };
    if !hash.update(message) {
        return false;
    }
    let Some(digest) = hash.finish() else {
        return false;
    };
    unsafe {
        let mut key = null_mut();
        if BCryptImportKeyPair(
            BCRYPT_ECDSA_P256_ALG_HANDLE,
            null_mut(),
            ECC_PUBLIC_BLOB.as_ptr(),
            &mut key,
            blob.as_ptr(),
            blob.len() as u32,
            0,
        ) != 0
        {
            return false;
        }
        // CNG takes P1363 signatures (32-byte r followed by 32-byte s).
        let status = BCryptVerifySignature(
            key,
            null_mut(),
            digest.as_ptr(),
            32,
            signature.as_ptr(),
            64,
            0,
        );
        BCryptDestroyKey(key);
        status == 0
    }
}

fn decimal(bytes: &[u8]) -> Option<u64> {
    if bytes.is_empty() || (bytes.len() > 1 && bytes[0] == b'0') {
        return None;
    }
    bytes.iter().try_fold(0u64, |n, &b| {
        if !b.is_ascii_digit() {
            return None;
        }
        n.checked_mul(10)?.checked_add(u64::from(b - b'0'))
    })
}

pub(crate) fn semver(bytes: &[u8]) -> Option<[u64; 3]> {
    let mut parts = bytes.split(|&b| b == b'.');
    let version = [
        decimal(parts.next()?)?,
        decimal(parts.next()?)?,
        decimal(parts.next()?)?,
    ];
    parts.next().is_none().then_some(version)
}

pub(crate) fn newer(version: &[u8]) -> bool {
    newer_than(version, CURRENT_VERSION)
}

fn newer_than(version: &[u8], current: &[u8]) -> bool {
    matches!((semver(version), semver(current)), (Some(a), Some(b)) if a > b)
}

fn hex<const N: usize>(bytes: &[u8]) -> Option<[u8; N]> {
    fn digit(b: u8) -> Option<u8> {
        match b {
            b'0'..=b'9' => Some(b - b'0'),
            b'a'..=b'f' => Some(b - b'a' + 10),
            _ => None,
        }
    }
    if bytes.len() != N * 2 {
        return None;
    }
    let mut out = [0; N];
    for (byte, pair) in out.iter_mut().zip(bytes.as_chunks::<2>().0) {
        *byte = digit(pair[0])? << 4 | digit(pair[1])?;
    }
    Some(out)
}

struct Manifest<'a> {
    signed: &'a [u8],
    digest: [u8; 32],
    signature: [u8; 64],
}

fn parse<'a>(bytes: &'a [u8], version: &[u8], size: u64) -> Option<Manifest<'a>> {
    if bytes.len() > MAX_MANIFEST || !(MIN_BYTES..=MAX_BYTES).contains(&size) {
        return None;
    }
    let mut lines = bytes.strip_suffix(b"\n")?.split(|&b| b == b'\n');
    if lines.next()? != b"KRAM-UPDATE-V1" || lines.next()? != version {
        return None;
    }
    let name = lines
        .next()?
        .strip_prefix(b"KRAM-Setup-")?
        .strip_suffix(b"-x64.exe")?;
    if name != version || decimal(lines.next()?)? != size {
        return None;
    }
    let digest = hex(lines.next()?)?;
    let signature_text = lines.next()?;
    let signature = hex(signature_text)?;
    if lines.next().is_some() {
        return None;
    }
    // Retain the final LF of the digest line in the signed bytes.
    let signed = &bytes[..bytes.len() - signature_text.len() - 1];
    Some(Manifest {
        signed,
        digest,
        signature,
    })
}

/// The version and size a saved record names. Only `verify` can accept them.
pub(crate) fn claims(bytes: &[u8]) -> Option<(&[u8], u64)> {
    let mut lines = bytes.split(|&b| b == b'\n').skip(1);
    Some((lines.next()?, decimal(lines.nth(1)?)?))
}

pub(crate) fn verify(bytes: &[u8], version: &[u8], size: u64) -> Option<[u8; 32]> {
    verify_against(bytes, version, size, CURRENT_VERSION)
}

fn verify_against(bytes: &[u8], version: &[u8], size: u64, current: &[u8]) -> Option<[u8; 32]> {
    if !newer_than(version, current) {
        return None;
    }
    let manifest = parse(bytes, version, size)?;
    valid_signature(PUBLIC_KEY, manifest.signed, &manifest.signature).then_some(manifest.digest)
}

/// The caller owns a locked, synchronous file handle positioned at byte zero.
/// Keep it locked through launch. This function consumes only the file contents.
pub(crate) unsafe fn verify_installer(file: Handle, size: u64, expected: &[u8; 32]) -> bool {
    if !(MIN_BYTES..=MAX_BYTES).contains(&size) {
        return false;
    }
    let Some(mut hash) = Sha256::new() else {
        return false;
    };
    let mut buffer = [0u8; 32 * 1024];
    let mut total = 0u64;
    loop {
        let mut read = 0;
        if crate::ReadFile(
            file,
            buffer.as_mut_ptr().cast(),
            buffer.len() as u32,
            &mut read,
            null_mut(),
        ) == 0
        {
            return false;
        }
        if read == 0 {
            return total == size && hash.finish().as_ref() == Some(expected);
        }
        let chunk = &buffer[..read as usize];
        if total == 0 && !chunk.starts_with(b"MZ") {
            return false;
        }
        total += u64::from(read);
        if total > size || !hash.update(chunk) {
            return false;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs::OpenOptions;
    use std::io::{Seek, Write};
    use std::os::windows::{fs::OpenOptionsExt, io::AsRawHandle};

    #[test]
    #[ignore = "requires a signed current or older Kram release and its installer"]
    fn pinned_release_fixture() {
        let mut bytes = std::fs::read(std::env::var_os("KRAM_TEST_MANIFEST").unwrap()).unwrap();
        let file = OpenOptions::new()
            .read(true)
            .share_mode(1) // FILE_SHARE_READ
            .open(std::env::var_os("KRAM_TEST_INSTALLER").unwrap())
            .unwrap();
        let size = file.metadata().unwrap().len();
        let version = bytes.split(|&b| b == b'\n').nth(1).unwrap().to_vec();
        assert!(!newer(&version));
        assert!(verify(&bytes, &version, size).is_none());
        assert!(verify_against(&bytes, &version, size, &version).is_none());
        let digest = verify_against(&bytes, &version, size, b"0.0.0").unwrap();
        assert!(unsafe { verify_installer(file.as_raw_handle(), size, &digest) });
        let signed_len = parse(&bytes, &version, size).unwrap().signed.len();
        for index in [signed_len - 2, signed_len] {
            let original = bytes[index];
            bytes[index] = if original == b'0' { b'1' } else { b'0' };
            assert!(parse(&bytes, &version, size).is_some());
            assert!(verify_against(&bytes, &version, size, b"0.0.0").is_none());
            bytes[index] = original;
        }
    }

    #[test]
    fn requires_canonical_newer_version() {
        assert!(!newer(env!("CARGO_PKG_VERSION").as_bytes()));
        assert!(!newer(b"0.0.0"));
        assert!(newer(b"999999.0.0"));
        for bad in [
            "",
            "1",
            "1.0",
            "1.0.0.0",
            "1..1",
            "1.02.0",
            "+3.0.0",
            "v9.0.0",
            "9.0.0-rc",
            "9.0.0 ",
            "18446744073709551616.0.0",
        ] {
            assert!(semver(bad.as_bytes()).is_none(), "{bad}");
        }
    }

    #[test]
    fn exact_signed_fields_and_line_endings() {
        let version = b"999999.3.2";
        let signed = format!(
            "KRAM-UPDATE-V1\n999999.3.2\nKRAM-Setup-999999.3.2-x64.exe\n65536\n{}\n",
            "ab".repeat(32)
        );
        let text = format!("{signed}{}\n", "cd".repeat(64));
        let bytes = text.as_bytes();
        let manifest = parse(bytes, version, MIN_BYTES).unwrap();
        assert_eq!(manifest.signed, signed.as_bytes());
        assert_eq!(manifest.digest, [0xab; 32]);
        assert_eq!(manifest.signature, [0xcd; 64]);
        assert!(verify(bytes, version, MIN_BYTES).is_none());
        assert!(parse(bytes, b"999999.3.1", MIN_BYTES).is_none());
        assert!(parse(bytes, version, MIN_BYTES + 1).is_none());
        for size in [MIN_BYTES - 1, MAX_BYTES, MAX_BYTES + 1] {
            let record = text.replace("65536", &size.to_string());
            assert_eq!(
                parse(record.as_bytes(), version, size).is_some(),
                size == MAX_BYTES
            );
        }
        for bad in [
            text.replace("V1", "V2"),
            text.replace("Setup-", "Setup-0"),
            text.replace("x64", "arm64"),
            text.replace("65536", "065536"),
            text.replace("ab", "AB"),
            text.replace("cd", "CD"),
            text.replacen("ab", "", 1),
            text.replacen("cd", "", 1),
            text.replace('\n', "\r\n"),
            text.trim_end().to_owned(),
            format!("{text}\n"),
            format!("{text}extra\n"),
        ] {
            assert!(
                parse(bad.as_bytes(), version, MIN_BYTES).is_none(),
                "{bad:?}"
            );
        }
    }

    #[test]
    fn cng_verifies_p256_and_rejects_changes() {
        // RFC 6979 Appendix A.2.5, P-256, SHA-256, message "sample".
        let key = hex(b"4543533120000000\
            60fed4ba255a9d31c961eb74c6356d68c049b8923b61fa6ce669622e60f29fb6\
            7903fe1008b8bc99a41ae9e95628bc64f2f1b20c2d7e9f5177a3c294d4462299")
        .unwrap();
        let mut sig = hex(
            b"efd48b2aacb6a8fd1140dd9cd45e81d69d2c877b56aaf991c34d0ea84eaf3716\
            f7cb1c942d657c41d436c7a1b6e29f65f3e900dbb9aff4064dc4ab2f843acda8",
        )
        .unwrap();
        assert!(valid_signature(&key, b"sample", &sig));
        assert!(!valid_signature(&key, b"sample\n", &sig));
        sig[0] ^= 1;
        assert!(!valid_signature(&key, b"sample", &sig));
    }

    #[test]
    fn locked_installer_requires_exact_length_mz_and_hash() {
        let path = std::env::temp_dir().join(format!("kram-verify-{}.tmp", std::process::id()));
        let mut file = OpenOptions::new()
            .read(true)
            .write(true)
            .create_new(true)
            .share_mode(0)
            .custom_flags(0x04000000) // FILE_FLAG_DELETE_ON_CLOSE
            .open(path)
            .unwrap();
        let mut data = vec![0; 65537];
        data[..2].copy_from_slice(b"MZ");
        data[65536] = 255;
        file.write_all(&data).unwrap();
        let digest =
            hex(b"04f7d2d14dcda6348a5bd4a1e51f5f37293cc2efa97773fc95dca62a0351193a").unwrap();
        let check = |file: &mut std::fs::File, size, expected: &[u8; 32]| {
            file.rewind().unwrap();
            unsafe { verify_installer(file.as_raw_handle(), size, expected) }
        };
        assert!(check(&mut file, 65537, &digest));
        assert!(!check(&mut file, 65536, &digest));
        assert!(!check(&mut file, 65538, &digest));
        assert!(!check(&mut file, 65537, &[0; 32]));
        file.rewind().unwrap();
        file.write_all(b"MZx").unwrap();
        assert!(!check(&mut file, 65537, &digest));
        file.rewind().unwrap();
        file.write_all(b"NZ\0").unwrap();
        let non_mz =
            hex(b"6c9ad6a7b57b2d53f2f5e52a5e3c25d03eaf1941941c084e165bd2bc9797ef4a").unwrap();
        assert!(!check(&mut file, 65537, &non_mz));
    }
}
