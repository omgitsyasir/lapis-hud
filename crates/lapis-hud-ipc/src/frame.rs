//! Reading lines of bounded length.

use std::io;

use tokio::io::{AsyncBufRead, AsyncBufReadExt};

/// The most bytes a line may have, without its newline.
pub(crate) const MAX_LINE: usize = 64 * 1024;

/// The next line into `line`, without its newline; `false` at a clean end. A line over
/// [`MAX_LINE`] and an end inside a line are errors, and at no point is more than that held.
pub(crate) async fn read_line(
    reader: &mut (impl AsyncBufRead + Unpin),
    line: &mut Vec<u8>,
) -> io::Result<bool> {
    line.clear();
    loop {
        let available = reader.fill_buf().await?;
        if available.is_empty() {
            return if line.is_empty() {
                Ok(false)
            } else {
                Err(io::ErrorKind::UnexpectedEof.into())
            };
        }
        let newline = available.iter().position(|&b| b == b'\n');
        let take = newline.unwrap_or(available.len());
        if take > MAX_LINE.saturating_sub(line.len()) {
            return Err(io::Error::new(io::ErrorKind::InvalidData, "line too long"));
        }
        line.extend(available.iter().take(take));
        let used = take + usize::from(newline.is_some());
        reader.consume(used);
        if newline.is_some() {
            return Ok(true);
        }
    }
}

#[cfg(test)]
mod tests {
    use tokio::io::BufReader;

    use super::*;

    async fn read(input: &[u8]) -> io::Result<Vec<Vec<u8>>> {
        // A small buffer, so that lines arrive in pieces.
        let mut reader = BufReader::with_capacity(7, input);
        let (mut line, mut lines) = (Vec::new(), Vec::new());
        while read_line(&mut reader, &mut line).await? {
            lines.push(line.clone());
        }
        Ok(lines)
    }

    #[tokio::test]
    async fn lines_are_split_at_newlines() {
        let lines = read(b"first\n\nsecond line\r\n").await.unwrap();
        assert_eq!(lines, [&b"first"[..], b"", b"second line\r"]);
    }

    #[tokio::test]
    async fn a_line_may_be_as_long_as_the_limit_and_no_longer() {
        let mut input = vec![b'a'; MAX_LINE];
        input.push(b'\n');
        assert_eq!(read(&input).await.unwrap()[0].len(), MAX_LINE);

        input.insert(0, b'a');
        let error = read(&input).await.unwrap_err();
        assert_eq!(error.kind(), io::ErrorKind::InvalidData);
    }

    #[tokio::test]
    async fn an_end_inside_a_line_is_an_error() {
        let error = read(b"whole\nhalf").await.unwrap_err();
        assert_eq!(error.kind(), io::ErrorKind::UnexpectedEof);
    }
}
