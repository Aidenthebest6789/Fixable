// Detached signature verification with Windows CNG. No new Cargo dependencies.
// The key is compiled in; it is never accepted from GitHub or the WebView.
use sha2::{Digest, Sha256};
use std::{ffi::c_void, ptr};
const PIN: &str = include_str!("../../security/update-public-key.txt");
pub const SIG_NAME: &str = "latest.json.sig";
pub const SIG_BYTES: u64 = 384;

fn parse(text: &str) -> Result<Option<Vec<u8>>, String> {
    let lines: Vec<_> = text.lines().map(str::trim)
        .filter(|s| !s.is_empty() && !s.starts_with('#')).collect();
    if lines.is_empty() { return Ok(None); }
    if lines.len() != 2 || lines[0] != "fixable-rsa3072-v1" || lines[1].len() != 768
        || !lines[1].bytes().all(|b| b.is_ascii_hexdigit()) {
        return Err("Invalid compiled publisher public key".into());
    }
    let n = lines[1].as_bytes().chunks_exact(2)
        .map(|c| u8::from_str_radix(std::str::from_utf8(c).unwrap(), 16))
        .collect::<Result<Vec<_>, _>>().map_err(|_| "Invalid publisher modulus")?;
    if n[0] < 128 || n[n.len()-1] & 1 == 0 {return Err("Invalid RSA-3072 modulus".into());}
    // BCRYPT_RSAKEY_BLOB: 6 LE DWORDs, then big-endian exponent and modulus.
    let mut blob = Vec::with_capacity(411);
    for word in [0x31415352u32, 3072, 3, 384, 0, 0] { blob.extend(word.to_le_bytes()); }
    blob.extend([1,0,1]);
    blob.extend(n);
    Ok(Some(blob))
}
pub fn required() -> Result<bool, String> {Ok(parse(PIN)?.is_some())}
type Handle = *mut c_void;
#[repr(C)]
struct Padding { algorithm: *const u16 }
#[link(name="bcrypt")]
extern "system" {
    fn BCryptOpenAlgorithmProvider(alg: *mut Handle, name: *const u16, implementation: *const u16, flags: u32) -> i32;
    fn BCryptCloseAlgorithmProvider(alg: Handle, flags: u32) -> i32;
    fn BCryptImportKeyPair(alg: Handle, import: Handle, kind: *const u16, key: *mut Handle, data: *const u8, length: u32, flags: u32) -> i32;
    fn BCryptDestroyKey(key: Handle) -> i32;
    fn BCryptVerifySignature(key: Handle, padding: *const Padding, digest: *const u8, len: u32, signature: *const u8, sig_len: u32, flags: u32) -> i32;
}
struct Algorithm(Handle);
impl Drop for Algorithm {fn drop(&mut self) {unsafe {BCryptCloseAlgorithmProvider(self.0,0);}}}
struct Key(Handle);
impl Drop for Key {fn drop(&mut self) {unsafe {BCryptDestroyKey(self.0);}}}
fn wide(s: &str)->Vec<u16>{s.encode_utf16().chain(Some(0)).collect()}
fn verify_blob(blob: &[u8], data: &[u8], signature: &[u8]) -> Result<(), String> {
    if signature.len() != SIG_BYTES as usize {return Err("Publisher signature has the wrong size".into());}
    let rsa=wide("RSA"); let typ=wide("RSAPUBLICBLOB"); let sha=wide("SHA256");
    let mut alg=ptr::null_mut();
    if unsafe{BCryptOpenAlgorithmProvider(&mut alg,rsa.as_ptr(),ptr::null(),0)} != 0 {return Err("Cannot initialize publisher-signature verifier".into());}
    let alg=Algorithm(alg); let mut key=ptr::null_mut();
    if unsafe{BCryptImportKeyPair(alg.0,ptr::null_mut(),typ.as_ptr(),&mut key,blob.as_ptr(),blob.len() as u32,0)} != 0 {return Err("Cannot import pinned publisher key".into());}
    let key=Key(key); let hash=Sha256::digest(data);
    let padding=Padding{algorithm:sha.as_ptr()};
    if unsafe{BCryptVerifySignature(key.0,&padding,hash.as_ptr(),32,signature.as_ptr(),signature.len() as u32,2)} != 0 {
        return Err("Publisher signature verification failed. No installer was launched.".into());
    }
    Ok(())
}
pub fn verify(data: &[u8], signature: Option<&[u8]>) -> Result<(), String> {
    if let Some(blob)=parse(PIN)? {
        verify_blob(&blob,data,signature.ok_or("Missing required publisher signature")?)
    } else {Ok(())}
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test] fn verifies_node_generated_fixture_and_rejects_tampering() {
        let pin=include_str!("../tests/fixtures/signature-public.txt");
        let blob=parse(pin).unwrap().unwrap();
        let signature=include_bytes!("../tests/fixtures/signature.bin");
        assert!(verify_blob(&blob,b"Fixable CNG signature interoperability fixture\n",signature).is_ok());
        assert!(verify_blob(&blob,b"Changed bytes",signature).is_err());
        assert!(verify_blob(&blob,b"Fixable CNG signature interoperability fixture\n",&signature[..383]).is_err());
    }
    #[test] fn pin_format() {
        assert!(parse("# not configured").unwrap().is_none());
        assert!(parse("fixable-rsa3072-v1\n123").is_err());
        let pin=format!("fixable-rsa3072-v1\n{}f", "a".repeat(767));
        let blob=parse(&pin).unwrap().unwrap();
        assert_eq!(blob.len(),411); assert_eq!(&blob[..4], b"RSA1");
        assert_eq!(&blob[24..27], &[1,0,1]);
    }
}
