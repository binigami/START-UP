struct Parser<'a> {
    s: &'a str,
}
impl Parser<'_> {
    fn take(&mut self, t: &str) -> bool {
        self.s = self.s.trim_start();
        if let Some(rest) = self.s.strip_prefix(t) {
            self.s = rest;
            true
        } else {
            false
        }
    }
    fn expr(&mut self, min: u8, depth: u8) -> Option<(f64, bool)> {
        if depth > 32 {
            return None;
        }
        let (mut n, mut pct) = if self.take("(") {
            let v = self.expr(0, depth + 1)?;
            self.take(")").then_some(v)?
        } else if self.take("-") {
            let (x, p) = self.expr(3, depth + 1)?;
            (-x, p)
        } else {
            let len = self
                .s
                .bytes()
                .take_while(|c| c.is_ascii_digit() || *c == b'.')
                .count();
            let x = self.s[..len].parse::<f64>().ok()?;
            self.s = &self.s[len..];
            (x, false)
        };
        if self.take("%") {
            n /= 100.;
            pct = true
        }
        while let Some((op, prec)) = [("+", 1), ("-", 1), ("*", 2), ("/", 2), ("of", 2), ("^", 3)]
            .into_iter()
            .find(|(op, p)| *p >= min && self.take(op))
        {
            let (mut rhs, relative) = self.expr(prec + u8::from(op != "^"), depth + 1)?;
            if relative && prec == 1 {
                rhs *= n
            }
            n = match op {
                "+" => n + rhs,
                "-" => n - rhs,
                "/" => n / rhs,
                "^" => n.powf(rhs),
                _ => n * rhs,
            };
            if !n.is_finite() {
                return None;
            }
            pct = false
        }
        Some((n, pct))
    }
}
fn unit(u: &str) -> Option<(u8, f64, f64)> {
    Some(match u {
        "km" => (0, 1000., 0.),
        "m" => (0, 1., 0.),
        "cm" => (0, 0.01, 0.),
        "mm" => (0, 0.001, 0.),
        "mi" => (0, 1609.344, 0.),
        "ft" => (0, 0.3048, 0.),
        "in" => (0, 0.0254, 0.),
        "kg" => (1, 1000., 0.),
        "g" => (1, 1., 0.),
        "lb" => (1, 453.59237, 0.),
        "oz" => (1, 28.349523125, 0.),
        "c" => (2, 1., 0.),
        "f" => (2, 5. / 9., 32.),
        "k" => (2, 1., 273.15),
        "kb" => (3, 1., 0.),
        "mb" => (3, 1024., 0.),
        "gb" => (3, 1048576., 0.),
        "tb" => (3, 1073741824., 0.),
        _ => return None,
    })
}
fn calculate(input: &str) -> Option<String> {
    if input.len() > 180 || !input.is_ascii() {
        return None;
    }
    let lower = input.trim().to_ascii_lowercase();
    let mut p = Parser { s: &lower };
    let (mut n, _) = p.expr(0, 0)?;
    let mut suffix = String::new();
    if !p.s.is_empty() {
        let mut words = p.s.split_whitespace();
        let (a, x, b) = unit(words.next()?)?;
        if words.next()? != "to" {
            return None;
        }
        let dest = words.next()?;
        let (d, y, e) = unit(dest)?;
        if a != d || words.next().is_some() {
            return None;
        }
        n = (n - b) * x / y + e;
        suffix = format!(" {dest}");
    } else if !lower.contains(['+', '-', '*', '/', '^', '%']) {
        return None;
    }
    if !n.is_finite() {
        return None;
    }
    let value = if n.abs() >= 1e15 || (n != 0. && n.abs() < 1e-8) {
        format!("{n:e}")
    } else {
        format!("{n:.10}")
            .trim_end_matches('0')
            .trim_end_matches('.')
            .to_owned()
    };
    Some(value + &suffix)
}
#[tauri::command]
pub fn inline_calc(
    window: tauri::WebviewWindow,
    query: String,
    copy: bool,
) -> Result<Option<String>, String> {
    if !matches!(window.label(), "start-drawer" | "living-menu") {
        return Err("Drawer required".into());
    }
    let result = calculate(&query);
    #[cfg(windows)]
    if copy {
        if let Some(value) = &result {
            crate::platform::windows::transfer::copy(&crate::clipboard::Content::Text(
                value.clone(),
            ))?
        }
    }
    Ok(result)
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn arithmetic() {
        for (q, r) in [
            ("1850 * 0.85", "1572.5"),
            ("4500 - 15%", "3825"),
            ("(4500 - 15%) / 3", "1275"),
            ("20% of 14500", "2900"),
            ("2^10 + 48", "1072"),
            ("2+3*4", "14"),
            ("2^3^2", "512"),
        ] {
            assert_eq!(calculate(q).as_deref(), Some(r), "{q}")
        }
    }
    #[test]
    fn units() {
        for (q, r) in [
            ("100 km to mi", "62.1371192237 mi"),
            ("32 f to c", "0 c"),
            ("2.5 gb to mb", "2560 mb"),
            ("1 kg to g", "1000 g"),
            ("0 c to k", "273.15 k"),
        ] {
            assert_eq!(calculate(q).as_deref(), Some(r))
        }
    }
    #[test]
    fn reject() {
        for q in [
            "1/0",
            "1+",
            "1..2*3",
            "(()",
            "2 kg to ft",
            "a",
            "1^999^999",
            "💡",
            "2**3",
            &"-".repeat(120),
            &"9".repeat(200),
        ] {
            assert!(calculate(q).is_none(), "{q}")
        }
    }
}
