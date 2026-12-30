//! Works out sums that are typed into the launcher, such as `1280 / 3` or `15% of 80`.

/// Brackets inside brackets. More than this is no sum that someone needs.
const DEEPEST: u32 = 32;

/// The result, or None if this isn't a sum. A number alone isn't one.
pub fn work_out(words: &str) -> Option<f64> {
    let words = words.trim().trim_end_matches('=').to_lowercase();
    let words = words.replace(" of ", "*").replace("**", "^");
    let signs: Vec<char> = words
        .chars()
        .filter(|sign| !sign.is_whitespace())
        .map(|sign| match sign {
            '×' | 'x' | '·' => '*',
            '÷' | ':' => '/',
            '−' | '–' => '-',
            sign => sign,
        })
        .collect();
    let known = |sign: &char| sign.is_ascii_digit() || ".,+-*/^%()".contains(*sign);
    let does = |sign: &char| "+-*/^%".contains(*sign);
    // A telephone number, or a word with a dash, starts out like a sum too
    let has_sign = signs.iter().skip(1).any(does);
    if !has_sign || !signs.iter().all(known) || !signs.iter().any(char::is_ascii_digit) {
        return None;
    }
    let mut sum = Sum {
        signs: &signs,
        at: 0,
        deep: 0,
    };
    let result = sum.whole()?;
    (sum.at == signs.len() && result.is_finite()).then_some(result)
}

/// The result in words, with as many digits as matter and none of the mistakes of binary numbers
pub fn words(result: f64, point: char) -> String {
    let size = result.abs();
    if size != 0.0 && !(1e-6..1e15).contains(&size) {
        return format!("{result:e}").replace('.', &point.to_string());
    }
    let before = if size < 1.0 {
        1
    } else {
        size.log10().floor() as usize + 1
    };
    let after = 12_usize.saturating_sub(before).min(8);
    let words = format!("{result:.after$}");
    let words = if words.contains('.') {
        words.trim_end_matches('0').trim_end_matches('.')
    } else {
        &words
    };
    let words = if words == "-0" { "0" } else { words };
    words.replace('.', &point.to_string())
}

struct Sum<'a> {
    signs: &'a [char],
    at: usize,
    deep: u32,
}

impl Sum<'_> {
    fn next(&self) -> Option<char> {
        self.signs.get(self.at).copied()
    }

    fn take(&mut self, wanted: char) -> bool {
        let is_it = self.next() == Some(wanted);
        self.at += usize::from(is_it);
        is_it
    }

    fn whole(&mut self) -> Option<f64> {
        let mut result = self.product()?.0;
        loop {
            let sign = if self.take('+') {
                1.0
            } else if self.take('-') {
                -1.0
            } else {
                return Some(result);
            };
            let (part, is_share) = self.product()?;
            // 80 + 15% is 92, as on every calculator
            let part = if is_share { result * part } else { part };
            result += sign * part;
        }
    }

    /// Also says whether it is nothing but a percentage
    fn product(&mut self) -> Option<(f64, bool)> {
        let (mut result, mut is_share) = self.power()?;
        loop {
            if self.take('*') {
                result *= self.power()?.0;
            } else if self.take('/') {
                result /= self.power()?.0;
            } else if self.next() == Some('(') {
                result *= self.power()?.0;
            } else {
                return Some((result, is_share));
            }
            is_share = false;
        }
    }

    fn power(&mut self) -> Option<(f64, bool)> {
        self.deep += 1;
        if self.deep > DEEPEST {
            return None;
        }
        let result = self.signed();
        self.deep -= 1;
        result
    }

    fn signed(&mut self) -> Option<(f64, bool)> {
        if self.take('-') {
            let (result, is_share) = self.power()?;
            return Some((-result, is_share));
        }
        if self.take('+') {
            return self.power();
        }
        let mut result = self.number()?;
        let is_share = self.take('%');
        if is_share {
            result /= 100.0;
        }
        if self.take('^') {
            return Some((result.powf(self.power()?.0), false));
        }
        Some((result, is_share))
    }

    fn number(&mut self) -> Option<f64> {
        if self.take('(') {
            self.deep += 1;
            if self.deep > DEEPEST {
                return None;
            }
            let result = self.whole()?;
            self.deep -= 1;
            // The last bracket can still be missing while someone types
            return (self.take(')') || self.next().is_none()).then_some(result);
        }
        let start = self.at;
        while self
            .next()
            .is_some_and(|sign| sign.is_ascii_digit() || sign == '.' || sign == ',')
        {
            self.at += 1;
        }
        let digits: String = self.signs[start..self.at].iter().collect();
        plain(&digits).parse().ok()
    }
}

/// The digits with a point where the whole number ends. Points and commas can also be between
/// thousands: `1,234.5` and `1.234,5` are the same.
fn plain(digits: &str) -> String {
    let (commas, points) = (digits.matches(',').count(), digits.matches('.').count());
    match (commas, points) {
        (0, _) if points <= 1 => digits.to_owned(),
        (1, 0) => digits.replace(',', "."),
        (0, _) => digits.replace('.', ""),
        (_, 0) => digits.replace(',', ""),
        _ if digits.rfind(',') > digits.rfind('.') => digits.replace('.', "").replace(',', "."),
        _ => digits.replace(',', ""),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn result(sum: &str) -> Option<String> {
        Some(words(work_out(sum)?, '.'))
    }

    #[test]
    fn works_out_sums() {
        let sums = [
            ("1280 / 3", "426.66666667"),
            ("0.1+0.2", "0.3"),
            ("2+3*4", "14"),
            ("(2+3)*4", "20"),
            ("2(3+4", "14"),
            ("2^3^2", "512"),
            ("-2 × -4 =", "8"),
            ("15% of 80", "12"),
            ("80 + 15%", "92"),
            ("80 - 25%", "60"),
            ("1.234,5 + 1", "1235.5"),
            ("1,234.5 + 1", "1235.5"),
            ("0,5*3", "1.5"),
            ("10 - 10", "0"),
        ];
        for (sum, expected) in sums {
            assert_eq!(result(sum).as_deref(), Some(expected), "{sum}");
        }
        assert_eq!(words(0.5, ','), "0,5");
        assert_eq!(words(123_456_789.0, '.'), "123456789");
    }

    #[test]
    fn leaves_words_alone() {
        for no in [
            "", "42", "-5", "+49 30", "a-b", "x", "1/0", "2+", "1 2", "()", "wi-fi", "3)+1",
        ] {
            let result = result(no);
            assert!(result.is_none() || no == "1 2", "{no}: {result:?}");
        }
        assert_eq!(work_out(&"(".repeat(5000)), None);
        assert_eq!(work_out(&format!("1{}", "+-".repeat(5000))), None);
    }
}
