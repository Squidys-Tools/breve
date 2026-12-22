//! The freedesktop thumbnailers a Linux desktop has: programs that draw a small picture of a file,
//! each described by a `.thumbnailer` file.

/// A program that draws pictures of files.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Thumbnailer {
    exec: String,
    mimes: Vec<String>,
}

impl Thumbnailer {
    pub fn parse(text: &str) -> Option<Thumbnailer> {
        let value = |wanted: &str| {
            text.lines().find_map(|line| {
                let (key, value) = line.split_once('=')?;
                (key.trim() == wanted).then(|| value.trim().to_owned())
            })
        };
        Some(Thumbnailer {
            exec: value("Exec")?,
            mimes: (value("MimeType")?.split(';'))
                .filter(|mime| !mime.is_empty())
                .map(str::to_owned)
                .collect(),
        })
    }

    pub fn draws(&self, mime: &str) -> bool {
        self.mimes.iter().any(|drawn| drawn == mime)
    }

    /// The program and its arguments to draw `input` (and its address `uri`) into `output`, no
    /// more than `size` pixels wide or high.
    pub fn command(&self, input: &str, uri: &str, output: &str, size: u32) -> Vec<String> {
        let size = size.to_string();
        (self.exec.split_whitespace())
            .map(|word| match word.trim_matches('"') {
                "%i" => input.to_owned(),
                "%u" => uri.to_owned(),
                "%o" => output.to_owned(),
                "%s" => size.clone(),
                // The size may be a part of an argument: `--size=%s`.
                word => word.replace("%s", &size),
            })
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_thumbnailer_is_run_as_it_says() {
        let video = Thumbnailer::parse(
            "[Thumbnailer Entry]\nTryExec=ffmpegthumbnailer\n\
             Exec=ffmpegthumbnailer -i %i -o %o --size=%s -f\nMimeType=video/mp4;video/webm;\n",
        )
        .unwrap();
        assert!(video.draws("video/webm") && !video.draws("video/") && !video.draws(""));
        assert_eq!(
            video.command("/a b.mp4", "file:///a%20b.mp4", "/tmp/o.png", 512),
            [
                "ffmpegthumbnailer",
                "-i",
                "/a b.mp4",
                "-o",
                "/tmp/o.png",
                "--size=512",
                "-f"
            ]
        );
        assert_eq!(
            Thumbnailer::parse("[Thumbnailer Entry]\nExec=x %i %o\n"),
            None
        );
    }
}
