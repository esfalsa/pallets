use crate::{CompressionAlgorithm, DumpUrl};
use anyhow::{anyhow, Context as _, Result};
use std::io::{self, Cursor, Read};

pub struct Client {
    user_agent: String,
}

pub struct DownloadedDump {
    compression: CompressionAlgorithm,
    inner: Box<dyn Read>,
}

impl Client {
    pub fn new(user_agent: impl Into<String>) -> Self {
        Self {
            user_agent: user_agent.into(),
        }
    }

    pub fn fetch(&self, url: DumpUrl) -> Result<DownloadedDump> {
        let response = ureq::get(url.as_str())
            .header("User-Agent", &self.user_agent)
            .call()
            .with_context(|| format!("Failed to download dump from {url}"))?;

        let mut reader = response.into_body().into_reader();
        let mut magic = [0u8; 4];
        reader
            .read_exact(&mut magic)
            .context("Failed to read response body")?;

        let source_compression = match magic {
            // https://www.rfc-editor.org/info/rfc1952/
            // 1f 8b: gzip magic number
            // 08: deflate compression
            [0x1F, 0x8B, 0x08, _] => CompressionAlgorithm::Gzip,
            // https://www.rfc-editor.org/info/rfc8878/
            // 28 b5 2f fd: zstd magic number (0xFD2FB528 little-endian)
            [0x28, 0xB5, 0x2F, 0xFD] => CompressionAlgorithm::Zstd,
            _ => {
                return Err(anyhow!(
                    "Downloaded file is not a gzip or zstd archive (magic: {:02x?})",
                    magic
                ))
            }
        };

        Ok(DownloadedDump {
            compression: source_compression,
            inner: Box::new(Cursor::new(magic).chain(reader)),
        })
    }
}

impl DownloadedDump {
    pub fn compression(&self) -> CompressionAlgorithm {
        self.compression
    }
}

impl Read for DownloadedDump {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        self.inner.read(buf)
    }
}
