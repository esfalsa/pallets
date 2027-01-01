use flate2::GzHeader;

use crate::CompressionAlgorithm;
use std::io::{self, Read};

pub fn transcode_stream<'a, R: Read + 'a>(
    input: R,
    from: CompressionAlgorithm,
    to: CompressionAlgorithm,
    level: Option<i32>,
) -> io::Result<Box<dyn Read + 'a>> {
    if from == to && level.is_none() {
        return Ok(Box::new(input));
    }

    if let Some(level) = level {
        if !to.is_valid_level(level) {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                format!("invalid {to} compression level {level}"),
            ));
        }
    }

    let (decompressed, gz_header): (Box<dyn Read>, Option<GzHeader>) = match from {
        CompressionAlgorithm::Gzip => {
            let decoder = flate2::read::GzDecoder::new(input);
            let header = decoder.header().cloned();
            (Box::new(decoder), header)
        }
        CompressionAlgorithm::Zstd => (Box::new(zstd::Decoder::new(input)?), None),
    };

    let output_stream: Box<dyn Read> = match to {
        CompressionAlgorithm::Gzip => {
            let mut builder = flate2::GzBuilder::new();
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
            Box::new(
                builder.read(
                    decompressed,
                    level
                        .map(|l| flate2::Compression::new(l as u32))
                        .unwrap_or_default(),
                ),
            )
        }
        CompressionAlgorithm::Zstd => Box::new(zstd::stream::read::Encoder::new(
            decompressed,
            level.unwrap_or(zstd::DEFAULT_COMPRESSION_LEVEL),
        )?),
    };

    Ok(output_stream)
}
