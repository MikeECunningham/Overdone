//! Unfiltered PNG rows in stored DEFLATE blocks. Identical files on every
//! platform, without an encoder version entering the recipe fingerprint.
//! Based on map_png.cpp from Overgrowth Online 0.52.
// SPDX-License-Identifier: Apache-2.0

const fn table() -> [u32; 256] {
    let mut t = [0; 256];
    let mut i = 0;
    while i < 256 {
        let mut c = i as u32;
        let mut j = 0;
        while j < 8 {
            c = (c >> 1) ^ if c & 1 != 0 { 0xedb88320 } else { 0 };
            j += 1;
        }
        t[i] = c;
        i += 1;
    }
    t
}
fn chunk(out: &mut Vec<u8>, name: &[u8; 4], bytes: &[u8]) {
    const CRC: [u32; 256] = table();
    out.extend_from_slice(&(bytes.len() as u32).to_be_bytes());
    let start = out.len();
    out.extend_from_slice(name);
    out.extend_from_slice(bytes);
    let mut c = !0u32;
    for &b in &out[start..] {
        c = CRC[((c as u8) ^ b) as usize] ^ (c >> 8);
    }
    out.extend_from_slice(&(!c).to_be_bytes());
}
pub(super) fn encode(n: usize, channels: u8, bits: u8, bytes: &[u8]) -> Vec<u8> {
    let line = n * usize::from(channels) * usize::from(bits / 8);
    assert_eq!(bytes.len(), n * line);
    let mut raw = Vec::with_capacity(n * (line + 1));
    for row in bytes.chunks_exact(line) {
        raw.push(0);
        raw.extend_from_slice(row);
    }
    let mut z = Vec::with_capacity(raw.len() + raw.len() / 12600 + 16);
    z.extend_from_slice(&[0x78, 1]);
    let mut blocks = raw.chunks(65535);
    while let Some(buf) = blocks.next() {
        let len = buf.len() as u16;
        z.push(u8::from(blocks.len() == 0));
        z.extend_from_slice(&len.to_le_bytes());
        z.extend_from_slice(&(!len).to_le_bytes());
        z.extend_from_slice(buf);
    }
    z.extend_from_slice(&super::adler32(&raw).to_be_bytes());
    let mut out = Vec::with_capacity(z.len() + 57);
    out.extend_from_slice(b"\x89PNG\r\n\x1a\n");
    let mut head = [0; 13];
    for pair in head[..8].chunks_mut(4) {
        pair.copy_from_slice(&(n as u32).to_be_bytes());
    }
    head[8] = bits;
    head[9] = match channels {
        1 => 0,
        3 => 2,
        4 => 6,
        _ => unreachable!(),
    };
    chunk(&mut out, b"IHDR", &head);
    chunk(&mut out, b"IDAT", &z);
    chunk(&mut out, b"IEND", &[]);
    out
}
