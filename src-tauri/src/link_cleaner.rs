pub fn clean(raw: &str) -> Option<String> {
    let raw = raw.trim();
    let url = tauri::Url::parse(raw).ok()?;
    if !matches!(url.scheme(), "http" | "https")
        || !url.has_host()
        || raw.chars().any(char::is_whitespace)
    {
        return None;
    }
    let (base, fragment) = raw
        .split_once('#')
        .map_or((raw, ""), |(a, _)| (a, &raw[a.len()..]));
    let Some((path, q)) = base.split_once('?') else {
        return Some(raw.into());
    };
    let parts = q
        .split('&')
        .filter(|pair| {
            let key = pair
                .split('=')
                .next()
                .unwrap_or_default()
                .to_ascii_lowercase();
            !key.starts_with("utm_")
                && !matches!(
                    key.as_str(),
                    "igsh"
                        | "igshid"
                        | "fbclid"
                        | "gclid"
                        | "yclid"
                        | "mc_cid"
                        | "mc_eid"
                        | "si"
                        | "spm"
                        | "ref_src"
                        | "ref_url"
                        | "feature"
                )
        })
        .collect::<Vec<_>>()
        .join("&");
    let sep = if parts.is_empty() { "" } else { "?" };
    Some(format!("{path}{sep}{parts}{fragment}"))
}
pub fn removed(raw:&str,clean:&str)->usize{
let params = |s: &str| {
                            s.split('#')
                                .next()
                                .unwrap_or_default()
                                .split_once('?')
                                .map_or(0, |(_, q)| q.split('&').filter(|v| !v.is_empty()).count())
                        };
                        params(raw).saturating_sub(params(clean))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn functional() {
        assert_eq!(
            clean("https://youtube.com/watch?v=a&utm_test=x&t=142&si=y&list=b&index=1#x").unwrap(),
            "https://youtube.com/watch?v=a&t=142&list=b&index=1#x"
        );
        for host in ["amazon.com", "daraz.pk"] {
            let base = format!("https://{host}/dp/abc?q=a%20b&page=2&id=3");
            assert_eq!(
                clean(&format!("{base}&igsh=a&fbclid=b&UTM_medium=ad")).unwrap(),
                base
            );
        }
    }
    #[test]
    fn schemes() {
        for x in [
            "file:///a",
            "javascript:alert(1)",
            "data:text/plain,x",
            "abc",
        ] {
            assert!(clean(x).is_none())
        }
    }
}

