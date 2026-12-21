use crate::error::{AppError, AppResult};
use flate2::read::ZlibDecoder;
use flate2::write::ZlibEncoder;
use flate2::Compression;
use serde_json::Value;
use std::io::{Read, Write};

/// payload[0] == 0 → 后面是原始 UTF-8 JSON
/// payload[0] == 1 → 后面是 zlib 压缩的 UTF-8 JSON
const FLAG_RAW: u8 = 0;
const FLAG_ZLIB: u8 = 1;
const COMPRESS_MIN: usize = 256;

pub fn pack_json(value: &Value) -> AppResult<Vec<u8>> {
    let raw = serde_json::to_vec(value)?;
    if raw.len() < COMPRESS_MIN {
        let mut out = Vec::with_capacity(1 + raw.len());
        out.push(FLAG_RAW);
        out.extend_from_slice(&raw);
        return Ok(out);
    }
    let mut enc = ZlibEncoder::new(Vec::new(), Compression::default());
    enc.write_all(&raw)?;
    let compressed = enc.finish()?;
    // 压缩没省空间就存原文
    if compressed.len() + 1 >= raw.len() {
        let mut out = Vec::with_capacity(1 + raw.len());
        out.push(FLAG_RAW);
        out.extend_from_slice(&raw);
        return Ok(out);
    }
    let mut out = Vec::with_capacity(1 + compressed.len());
    out.push(FLAG_ZLIB);
    out.extend_from_slice(&compressed);
    Ok(out)
}

pub fn unpack_json(bytes: &[u8]) -> AppResult<Value> {
    if bytes.is_empty() {
        return Err(AppError::msg("空数据"));
    }
    match bytes[0] {
        FLAG_RAW => Ok(serde_json::from_slice(&bytes[1..])?),
        FLAG_ZLIB => {
            let mut dec = ZlibDecoder::new(&bytes[1..]);
            let mut raw = Vec::new();
            dec.read_to_end(&mut raw)?;
            Ok(serde_json::from_slice(&raw)?)
        }
        _ => {
            // 兼容旧版纯 JSON 文本
            match serde_json::from_slice::<Value>(bytes) {
                Ok(v) => Ok(v),
                Err(_) => {
                    let s = String::from_utf8_lossy(bytes);
                    Ok(serde_json::from_str(&s)?)
                }
            }
        }
    }
}

pub fn unpack_json_from_row(payload: Option<Vec<u8>>, legacy_text: Option<String>) -> AppResult<Value> {
    if let Some(bytes) = payload {
        if !bytes.is_empty() {
            return unpack_json(&bytes);
        }
    }
    if let Some(s) = legacy_text {
        return Ok(serde_json::from_str(&s)?);
    }
    Err(AppError::msg("记录数据损坏"))
}
