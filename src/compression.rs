use crate::CompressionAlgorithm;
use anyhow::{Context, Result};
use flate2::{GzBuilder, GzHeader};
use std::io::{Read, Write};

pub(crate) fn recompress_dump<R: Read, W: Write>(
    input: R,
    output: W,
    input_compression: CompressionAlgorithm,
    output_compression: CompressionAlgorithm,
    output_level: Option<i32>,
) -> Result<()> {
    let (mut reader, gz_header): (Box<dyn Read + '_>, Option<GzHeader>) = match input_compression {
        CompressionAlgorithm::Gzip => {
            let decoder = flate2::read::GzDecoder::new(input);
            let header = decoder
                .header()
                .cloned()
                .context("Failed to read gzip header")?;
            (Box::new(decoder), Some(header))
        }
        CompressionAlgorithm::Zstd => {
            let decoder = zstd::stream::read::Decoder::new(input)?;
            (Box::new(decoder), None)
        }
    };

    match output_compression {
        CompressionAlgorithm::Gzip => {
            let mut builder = GzBuilder::new();
            if let Some(header) = gz_header {
                builder = builder
                    .mtime(header.mtime())
                    .operating_system(header.operating_system());
                if let Some(extra) = header.extra() {
                    builder = builder.extra(extra);
                }
                if let Some(filename) = header.filename() {
                    builder = builder.filename(filename);
                }
                if let Some(comment) = header.comment() {
                    builder = builder.comment(comment);
                }
            }
            let gz_level = match output_level {
                Some(level) => flate2::Compression::new(level as u32),
                None => flate2::Compression::default(),
            };
            let mut writer = builder.write(output, gz_level);
            std::io::copy(&mut reader, &mut writer)?;
            writer.finish()?;
        }
        CompressionAlgorithm::Zstd => {
            let mut writer = zstd::stream::write::Encoder::new(
                output,
                output_level.unwrap_or(zstd::DEFAULT_COMPRESSION_LEVEL),
            )?;
            std::io::copy(&mut reader, &mut writer)?;
            writer.finish()?;
        }
    }

    Ok(())
}
