//! 모델 내려받기 — 로그인 없이 공개 주소에서 Qwen3.5-4B(4bit) 를 받아 둔다.
//!
//! 이 모듈이 맡는 것은 **계획·이어받기 위치·진행률·검증**이다(전부 std).
//! 실제 바이트 전송은 앱 다리(안드로이드 HTTP)가 하고, 조각이 올 때마다
//! `verdict` 로 상태를 다시 잰다. 받은 파일은 크기와 SHA-256, 그리고 GGUF
//! 머리(아키텍처 이름)까지 확인해야 "완료"가 된다.
//!
//! 받는 곳(공개, 토큰 불필요):
//!   unsloth/Qwen3.5-4B-GGUF @ e87f1764
//!     · Qwen3.5-4B-Q4_K_M.gguf   2,740,937,888 B  (본체, 4bit 양자화)
//!     · mmproj-F16.gguf            672,423,616 B  (비전 타워)

use crate::json;

/// 받을 파일 하나.
pub struct Remote {
    pub name: &'static str,
    pub url: &'static str,
    pub bytes: u64,
    pub sha256: &'static str,
    pub note: &'static str,
}

const REPO: &str = "https://huggingface.co/unsloth/Qwen3.5-4B-GGUF/resolve/e87f176479d0855a907a41277aca2f8ee7a09523";

pub const FILES: [Remote; 2] = [
    Remote {
        name: "Qwen3.5-4B-Q4_K_M.gguf",
        url: concat!(
            "https://huggingface.co/unsloth/Qwen3.5-4B-GGUF/resolve/e87f176479d0855a907a41277aca2f8ee7a09523",
            "/Qwen3.5-4B-Q4_K_M.gguf?download=true"
        ),
        bytes: 2_740_937_888,
        sha256: "00fe7986ff5f6b463e62455821146049db6f9313603938a70800d1fb69ef11a4",
        note: "본체 4bit (2.55GiB)",
    },
    Remote {
        name: "mmproj-F16.gguf",
        url: concat!(
            "https://huggingface.co/unsloth/Qwen3.5-4B-GGUF/resolve/e87f176479d0855a907a41277aca2f8ee7a09523",
            "/mmproj-F16.gguf?download=true"
        ),
        bytes: 672_423_616,
        sha256: "cd88edcf8d031894960bb0c9c5b9b7e1fea6ebee02b9f7ce925a00d12891f864",
        note: "비전 타워 (641MiB)",
    },
];

pub fn total_bytes() -> u64 {
    FILES.iter().map(|f| f.bytes).sum()
}

/// 파일 상태 — 화면이 그대로 읽는다.
#[derive(Clone, Debug, PartialEq)]
pub struct FileState {
    pub name: String,
    pub expected: u64,
    pub have: u64,
    /// "missing" | "partial" | "complete" | "extra"(크기보다 큼)
    pub status: String,
    /// GGUF 머리에서 읽은 아키텍처(읽었으면)
    pub arch: String,
}

impl FileState {
    pub fn pct(&self) -> f32 {
        if self.expected == 0 {
            return 0.0;
        }
        (self.have as f64 / self.expected as f64).clamp(0.0, 1.0) as f32 * 100.0
    }
}

pub fn path_of(dir: &str, name: &str) -> String {
    if dir.ends_with('/') {
        format!("{dir}{name}")
    } else {
        format!("{dir}/{name}")
    }
}

/// 지금까지 받은 양으로 상태를 잰다 — 이어받기 위치가 곧 `have` 다.
pub fn state(dir: &str) -> Vec<FileState> {
    FILES
        .iter()
        .map(|f| {
            let p = path_of(dir, f.name);
            let have = std::fs::metadata(&p).map(|m| m.len()).unwrap_or(0);
            let status = if have == 0 {
                "missing"
            } else if have == f.bytes {
                "complete"
            } else if have > f.bytes {
                "extra"
            } else {
                "partial"
            };
            let arch = if have >= 64 { gguf_arch(&p).unwrap_or_default() } else { String::new() };
            FileState {
                name: f.name.to_string(),
                expected: f.bytes,
                have,
                status: status.to_string(),
                arch,
            }
        })
        .collect()
}

pub fn state_json(dir: &str) -> String {
    let st = state(dir);
    let mut o = String::from("{\"ok\":true,\"total\":");
    o.push_str(&total_bytes().to_string());
    o.push_str(",\"have\":");
    o.push_str(&st.iter().map(|s| s.have).sum::<u64>().to_string());
    o.push_str(",\"files\":[");
    for (k, s) in st.iter().enumerate() {
        if k > 0 {
            o.push(',');
        }
        o.push_str(&format!(
            "{{\"name\":\"{}\",\"expected\":{},\"have\":{},\"pct\":{:.1},\"status\":\"{}\",\"arch\":\"{}\"}}",
            json::esc(&s.name),
            s.expected,
            s.have,
            s.pct(),
            s.status,
            json::esc(&s.arch)
        ));
    }
    o.push_str("]}");
    o
}

/// 내려받기 계획 — 주소·크기·이어받을 위치.
pub fn plan_json(dir: &str) -> String {
    let st = state(dir);
    let mut o = String::from("{\"ok\":true,\"model\":\"Qwen3.5-4B (Q4_K_M + mmproj F16)\",\"total\":");
    o.push_str(&total_bytes().to_string());
    o.push_str(",\"files\":[");
    for (k, f) in FILES.iter().enumerate() {
        if k > 0 {
            o.push(',');
        }
        let resume = st.get(k).map(|s| s.have).unwrap_or(0);
        // 이미 끝난 파일은 다시 받지 않는다
        let resume = if resume >= f.bytes { f.bytes } else { resume };
        o.push_str(&format!(
            "{{\"name\":\"{}\",\"url\":\"{}\",\"bytes\":{},\"resume\":{},\"sha256\":\"{}\",\"note\":\"{}\"}}",
            json::esc(f.name),
            json::esc(f.url),
            f.bytes,
            resume,
            f.sha256,
            json::esc(f.note)
        ));
    }
    o.push_str("]}");
    o
}

/* ── GGUF 머리 읽기 ─────────────────────────────────────────────────── */

fn u32_at(b: &[u8], p: usize) -> Option<u32> {
    b.get(p..p + 4).map(|s| u32::from_le_bytes([s[0], s[1], s[2], s[3]]))
}

fn u64_at(b: &[u8], p: usize) -> Option<u64> {
    b.get(p..p + 8).map(|s| u64::from_le_bytes([s[0], s[1], s[2], s[3], s[4], s[5], s[6], s[7]]))
}

/// GGUF 값 하나를 건너뛴다(문자열이면 그 값을 돌려준다).
fn skip_value(b: &[u8], p: usize, ty: u32) -> Option<(usize, Option<String>)> {
    match ty {
        0 | 1 | 7 => Some((p + 1, None)),
        2 | 3 => Some((p + 2, None)),
        4 | 5 | 6 => Some((p + 4, None)),
        8 => {
            let n = u64_at(b, p)? as usize;
            let s = b.get(p + 8..p + 8 + n)?;
            Some((p + 8 + n, Some(String::from_utf8_lossy(s).to_string())))
        }
        9 => {
            let et = u32_at(b, p)?;
            let n = u64_at(b, p + 4)?;
            let mut q = p + 12;
            for _ in 0..n.min(100_000) {
                q = skip_value(b, q, et)?.0;
            }
            Some((q, None))
        }
        10 | 11 | 12 => {
            if ty == 10 {
                let et = u64_at(b, p)? as u32;
                let n = u64_at(b, p + 8)?;
                let mut q = p + 16;
                for _ in 0..n.min(100_000) {
                    q = skip_value(b, q, et)?.0;
                }
                Some((q, None))
            } else {
                let n = u64_at(b, p)? as usize;
                let s = b.get(p + 8..p + 8 + n)?;
                Some((p + 8 + n, Some(String::from_utf8_lossy(s).to_string())))
            }
        }
        _ => None,
    }
}

/// GGUF 파일 머리의 `general.architecture` 를 읽는다 ("qwen35").
pub fn gguf_arch(path: &str) -> Option<String> {
    use std::io::Read;
    let mut f = std::fs::File::open(path).ok()?;
    let mut head = vec![0u8; 2 * 1024 * 1024];
    let n = f.read(&mut head).ok()?;
    head.truncate(n);
    gguf_arch_bytes(&head)
}

pub fn gguf_arch_bytes(b: &[u8]) -> Option<String> {
    if b.get(0..4)? != b"GGUF" {
        return None;
    }
    let ver = u32_at(b, 4)?;
    if ver < 2 || ver > 3 {
        return None;
    }
    let n_kv = u64_at(b, 16)?;
    let mut p = 24usize;
    let mut arch = String::new();
    for _ in 0..n_kv.min(4096) {
        let n = u64_at(b, p)? as usize;
        let key = String::from_utf8_lossy(b.get(p + 8..p + 8 + n)?).to_string();
        p += 8 + n;
        let ty = u32_at(b, p)?;
        p += 4;
        let (np, val) = skip_value(b, p, ty)?;
        p = np;
        if key == "general.architecture" {
            arch = val.unwrap_or_default();
            break;
        }
    }
    if arch.is_empty() {
        None
    } else {
        Some(arch)
    }
}

/* ── SHA-256 (std 만, 파일을 흘려 읽는다) ───────────────────────────── */

const K: [u32; 64] = [
    0x428a2f98, 0x71374491, 0xb5c0fbcf, 0xe9b5dba5, 0x3956c25b, 0x59f111f1, 0x923f82a4, 0xab1c5ed5,
    0xd807aa98, 0x12835b01, 0x243185be, 0x550c7dc3, 0x72be5d74, 0x80deb1fe, 0x9bdc06a7, 0xc19bf174,
    0xe49b69c1, 0xefbe4786, 0x0fc19dc6, 0x240ca1cc, 0x2de92c6f, 0x4a7484aa, 0x5cb0a9dc, 0x76f988da,
    0x983e5152, 0xa831c66d, 0xb00327c8, 0xbf597fc7, 0xc6e00bf3, 0xd5a79147, 0x06ca6351, 0x14292967,
    0x27b70a85, 0x2e1b2138, 0x4d2c6dfc, 0x53380d13, 0x650a7354, 0x766a0abb, 0x81c2c92e, 0x92722c85,
    0xa2bfe8a1, 0xa81a664b, 0xc24b8b70, 0xc76c51a3, 0xd192e819, 0xd6990624, 0xf40e3585, 0x106aa070,
    0x19a4c116, 0x1e376c08, 0x2748774c, 0x34b0bcb5, 0x391c0cb3, 0x4ed8aa4a, 0x5b9cca4f, 0x682e6ff3,
    0x748f82ee, 0x78a5636f, 0x84c87814, 0x8cc70208, 0x90befffa, 0xa4506ceb, 0xbef9a3f7, 0xc67178f2,
];

pub struct Sha256 {
    h: [u32; 8],
    buf: [u8; 64],
    n: usize,
    len: u64,
}

impl Default for Sha256 {
    fn default() -> Self {
        Self::new()
    }
}

impl Sha256 {
    pub fn new() -> Sha256 {
        Sha256 {
            h: [
                0x6a09e667, 0xbb67ae85, 0x3c6ef372, 0xa54ff53a, 0x510e527f, 0x9b05688c, 0x1f83d9ab, 0x5be0cd19,
            ],
            buf: [0; 64],
            n: 0,
            len: 0,
        }
    }

    pub fn update(&mut self, mut data: &[u8]) {
        self.len += data.len() as u64;
        if self.n > 0 {
            let take = (64 - self.n).min(data.len());
            self.buf[self.n..self.n + take].copy_from_slice(&data[..take]);
            self.n += take;
            data = &data[take..];
            if self.n == 64 {
                let block = self.buf;
                self.compress(&block);
                self.n = 0;
            }
        }
        while data.len() >= 64 {
            let mut block = [0u8; 64];
            block.copy_from_slice(&data[..64]);
            self.compress(&block);
            data = &data[64..];
        }
        if !data.is_empty() {
            self.buf[..data.len()].copy_from_slice(data);
            self.n = data.len();
        }
    }

    pub fn finish(mut self) -> [u8; 32] {
        let bits = self.len.wrapping_mul(8);
        let mut pad = [0u8; 72];
        pad[0] = 0x80;
        let zeros = (55usize.wrapping_sub(self.len as usize % 64)) % 64;
        let total = 1 + zeros;
        self.update(&pad[..total]);
        self.update(&bits.to_be_bytes());
        let mut out = [0u8; 32];
        for (i, w) in self.h.iter().enumerate() {
            out[i * 4..i * 4 + 4].copy_from_slice(&w.to_be_bytes());
        }
        out
    }

    fn compress(&mut self, b: &[u8; 64]) {
        let mut w = [0u32; 64];
        for i in 0..16 {
            w[i] = u32::from_be_bytes([b[i * 4], b[i * 4 + 1], b[i * 4 + 2], b[i * 4 + 3]]);
        }
        for i in 16..64 {
            let s0 = w[i - 15].rotate_right(7) ^ w[i - 15].rotate_right(18) ^ (w[i - 15] >> 3);
            let s1 = w[i - 2].rotate_right(17) ^ w[i - 2].rotate_right(19) ^ (w[i - 2] >> 10);
            w[i] = w[i - 16]
                .wrapping_add(s0)
                .wrapping_add(w[i - 7])
                .wrapping_add(s1);
        }
        let mut v = self.h;
        for i in 0..64 {
            let s1 = v[4].rotate_right(6) ^ v[4].rotate_right(11) ^ v[4].rotate_right(25);
            let ch = (v[4] & v[5]) ^ (!v[4] & v[6]);
            let t1 = v[7]
                .wrapping_add(s1)
                .wrapping_add(ch)
                .wrapping_add(K[i])
                .wrapping_add(w[i]);
            let s0 = v[0].rotate_right(2) ^ v[0].rotate_right(13) ^ v[0].rotate_right(22);
            let maj = (v[0] & v[1]) ^ (v[0] & v[2]) ^ (v[1] & v[2]);
            let t2 = s0.wrapping_add(maj);
            v[7] = v[6];
            v[6] = v[5];
            v[5] = v[4];
            v[4] = v[3].wrapping_add(t1);
            v[3] = v[2];
            v[2] = v[1];
            v[1] = v[0];
            v[0] = t1.wrapping_add(t2);
        }
        for i in 0..8 {
            self.h[i] = self.h[i].wrapping_add(v[i]);
        }
    }
}

pub fn sha256_file(path: &str) -> Option<String> {
    use std::io::Read;
    let mut f = std::fs::File::open(path).ok()?;
    let mut h = Sha256::new();
    let mut buf = vec![0u8; 1 << 20];
    loop {
        let n = f.read(&mut buf).ok()?;
        if n == 0 {
            break;
        }
        h.update(&buf[..n]);
    }
    let d = h.finish();
    let mut s = String::with_capacity(64);
    for byte in d {
        s.push_str(&format!("{byte:02x}"));
    }
    Some(s)
}

/// 한 파일의 최종 검증 — 크기 · SHA-256 · GGUF 아키텍처.
pub fn verify(dir: &str, name: &str) -> (bool, String) {
    let Some(f) = FILES.iter().find(|f| f.name == name) else {
        return (false, "모르는 파일".to_string());
    };
    let p = path_of(dir, f.name);
    let have = std::fs::metadata(&p).map(|m| m.len()).unwrap_or(0);
    if have == 0 {
        return (false, "아직 받지 않음".to_string());
    }
    if have != f.bytes {
        return (false, format!("크기 다름 ({have} / {})", f.bytes));
    }
    let arch = gguf_arch(&p).unwrap_or_default();
    if !arch.starts_with("qwen35") && !arch.starts_with("clip") && !arch.starts_with("qwen2vl") {
        return (false, format!("GGUF 머리 아님 (arch={arch:?})"));
    }
    match sha256_file(&p) {
        Some(h) if h == f.sha256 => (true, format!("검증 완료 · {arch}")),
        Some(h) => (false, format!("SHA-256 다름 ({}…)", &h[..12.min(h.len())])),
        None => (false, "파일을 읽지 못함".to_string()),
    }
}

pub fn verify_json(dir: &str, name: &str) -> String {
    let (ok, msg) = verify(dir, name);
    format!("{{\"ok\":{},\"name\":\"{}\",\"message\":\"{}\"}}", ok, json::esc(name), json::esc(&msg))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sha256_known_vectors() {
        let mut h = Sha256::new();
        h.update(b"");
        let empty = h.finish();
        assert_eq!(
            empty.iter().map(|b| format!("{b:02x}")).collect::<String>(),
            "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855"
        );
        let mut h = Sha256::new();
        h.update(b"abc");
        assert_eq!(
            h.finish().iter().map(|b| format!("{b:02x}")).collect::<String>(),
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );
        // 긴 입력(블록 경계)도 같은 값이 나와야 한다 — 나눠 넣어도 같다
        let data: Vec<u8> = (0..1000u32).map(|i| (i % 251) as u8).collect();
        let mut a = Sha256::new();
        a.update(&data);
        let one = a.finish();
        let mut b = Sha256::new();
        for chunk in data.chunks(7) {
            b.update(chunk);
        }
        assert_eq!(one, b.finish());
    }

    fn gguf_head(arch: &str) -> Vec<u8> {
        let mut v = Vec::new();
        v.extend_from_slice(b"GGUF");
        v.extend_from_slice(&3u32.to_le_bytes());
        v.extend_from_slice(&1u64.to_le_bytes()); // tensors
        v.extend_from_slice(&2u64.to_le_bytes()); // kv count
        let key = b"general.architecture";
        v.extend_from_slice(&(key.len() as u64).to_le_bytes());
        v.extend_from_slice(key);
        v.extend_from_slice(&8u32.to_le_bytes()); // string type
        v.extend_from_slice(&(arch.len() as u64).to_le_bytes());
        v.extend_from_slice(arch.as_bytes());
        let k2 = b"qwen35.block_count";
        v.extend_from_slice(&(k2.len() as u64).to_le_bytes());
        v.extend_from_slice(k2);
        v.extend_from_slice(&4u32.to_le_bytes()); // u32
        v.extend_from_slice(&32u32.to_le_bytes());
        v
    }

    #[test]
    fn gguf_architecture_is_read() {
        assert_eq!(gguf_arch_bytes(&gguf_head("qwen35")).as_deref(), Some("qwen35"));
        assert!(gguf_arch_bytes(b"not a gguf file at all").is_none());
    }

    #[test]
    fn state_tracks_resume_offset() {
        let dir = std::env::temp_dir().join(format!("dg-dl-{}", std::process::id()));
        let _ = std::fs::create_dir_all(&dir);
        let d = dir.to_string_lossy().to_string();
        // 아무것도 없으면 missing
        let st = state(&d);
        assert_eq!(st[0].status, "missing");
        assert_eq!(st[0].have, 0);
        // 일부만 받으면 partial, 그 길이가 이어받기 위치
        let p = path_of(&d, FILES[0].name);
        std::fs::write(&p, vec![0u8; 1234]).unwrap();
        let st = state(&d);
        assert_eq!(st[0].status, "partial");
        assert_eq!(st[0].have, 1234);
        assert!(st[0].pct() > 0.0 && st[0].pct() < 1.0);
        // 계획의 resume 이 그 길이와 같아야 한다
        let plan = plan_json(&d);
        assert!(plan.contains("\"resume\":1234"), "{plan}");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn plan_lists_both_files_with_sizes() {
        let plan = plan_json("/data/user/0/com.hsh.diagrambrain/files/models");
        assert!(plan.contains("Qwen3.5-4B-Q4_K_M.gguf"));
        assert!(plan.contains("mmproj-F16.gguf"));
        assert!(plan.contains(&total_bytes().to_string()));
        assert!(plan.contains("https://huggingface.co/"));
    }
}
