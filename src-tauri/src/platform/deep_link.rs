//! The only externally navigable routes. Parsing is deliberately not URL
//! normalization: percent encoding, queries, fragments and extra slashes fail.
use std::ffi::OsString;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum EngineRoute {
    Engines,
    Ffmpeg,
    LibreOffice,
}

impl EngineRoute {
    pub(crate) fn studio(self) -> &'static str {
        match self {
            Self::Engines => "engines",
            Self::Ffmpeg => "ffmpeg",
            Self::LibreOffice => "soffice",
        }
    }

    fn parse(uri: &str) -> Option<Self> {
        if uri.len() > 128 || !uri.is_ascii() || uri.bytes().any(|c| c.is_ascii_control()) {
            return None;
        }
        let (scheme, rest) = uri.split_once("://")?;
        if !scheme.eq_ignore_ascii_case("jugaados") {
            return None;
        }
        // Exactly one optional trailing slash. URI paths are case-sensitive.
        let rest = rest.strip_suffix('/').unwrap_or(rest);
        let (host, path) = rest.split_once('/').unwrap_or((rest, ""));
        if !host.eq_ignore_ascii_case("engines") || rest.ends_with('/') {
            return None;
        }
        match path {
            "" => Some(Self::Engines),
            "ffmpeg" => Some(Self::Ffmpeg),
            "libreoffice" => Some(Self::LibreOffice),
            _ => None,
        }
    }

    /// Accept no argument (normal launch), or exactly one valid URI. Never
    /// scan arbitrary arguments for a route; a valid URI plus a flag is invalid.
    pub(crate) fn from_args(args: impl IntoIterator<Item = OsString>) -> Result<Option<Self>, ()> {
        let mut args = args.into_iter();
        let Some(arg) = args.next() else {
            return Ok(None);
        };
        if args.next().is_some() {
            return Err(());
        }
        arg.to_str().and_then(Self::parse).map(Some).ok_or(())
    }
}

/// Shell command is literal executable path + one quoted URL placeholder.
/// Reject placeholder metacharacters in the executable path itself.
pub(crate) fn command(exe: &str) -> Option<String> {
    if exe.is_empty() || exe.contains(['"', '%']) || exe.chars().any(char::is_control) {
        return None;
    }
    Some(format!(r#""{exe}" "%1""#))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn accepts_exact_routes() {
        use EngineRoute::*;
        for (uri, route) in [
            ("jugaados://engines", Engines),
            ("JUGAADOS://Engines/", Engines),
            ("jugaados://engines/ffmpeg", Ffmpeg),
            ("JugaadOS://ENGINES/ffmpeg/", Ffmpeg),
            ("jugaados://engines/libreoffice", LibreOffice),
            ("jugaados://engines/libreoffice/", LibreOffice),
        ] {
            assert_eq!(EngineRoute::from_args([uri.into()]), Ok(Some(route)));
            assert!(matches!(route.studio(), "engines" | "ffmpeg" | "soffice"));
        }
        assert_eq!(EngineRoute::from_args([]), Ok(None));
    }

    #[test]
    fn rejects_routes_that_need_normalization_or_extra_arguments() {
        for uri in [
            "jugaados://--evil",
            "jugaados://engines/../ffmpeg",
            "jugaados://engines/ffmpeg?install=1",
            "jugaados://engines/ffmpeg#here",
            "jugaados://engines//",
            "jugaados://engines//ffmpeg",
            "jugaados://engines/ffmpeg//",
            "jugaados://engines/FFMPEG",
            "jugaados://engines/%66fmpeg",
            "jugaados://engines:80",
            "jugaados://someone@engines",
            "jugaados://engines/soffice",
            "jugaados://engines/ffmpeg --evil",
            "jugaados://engines/\nffmpeg",
            "jugaados://engines/\0",
            "jugaados://engines\\ffmpeg",
            " jugaados://engines",
            "https://engines",
            "--help",
            "",
        ] {
            assert!(EngineRoute::from_args([uri.into()]).is_err(), "{uri:?}");
        }
        assert!(EngineRoute::from_args([format!("jugaados://engines/{}", "x".repeat(129)).into()]).is_err());
        assert!(EngineRoute::from_args(["jugaados://engines".into(), "--evil".into()]).is_err());
    }

    #[test]
    fn quotes_executable_and_placeholder_without_expansion() {
        assert_eq!(
            command(r"C:\Users\Jane Doe\JugaadOS — اردو\startup.exe").unwrap(),
            r#""C:\Users\Jane Doe\JugaadOS — اردو\startup.exe" "%1""#
        );
        for path in ["", "startup\".exe", "startup\r.exe", "C:\\%1\\startup.exe"] {
            assert!(command(path).is_none());
        }
    }
}
