//! `new Date(string)` and `Date.prototype.toUTCString()` exactly as V8 9.4 (Node 16.14.2) implements
//! them: the ES5 ISO parser with fall-through into the legacy (Safari-compatible) parser
//! (src/date/dateparser-inl.h, dateparser.cc), then MakeDay/MakeTime/TimeClip. The process runs with
//! TZ=UTC, as partytime2 did, so local time is UTC.

use crate::jscompat::convert::{to_js_string, to_number};
use crate::jsvalue::JsValue;

const NONE: i32 = i32::MAX; // V8 kNone

#[derive(Clone, Copy, Debug, PartialEq)]
enum KeywordType {
    Invalid,
    MonthName,
    TimeZoneName,
    TimeSeparator,
    AmPm,
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Token {
    Invalid,
    Unknown,
    WhiteSpace,
    Number {
        value: i32,
        length: usize,
    },
    Symbol(u16),
    Keyword {
        kind: KeywordType,
        value: i32,
        length: usize,
    },
    EndOfInput,
}

impl Token {
    fn is_number(&self) -> bool {
        matches!(self, Token::Number { .. })
    }
    fn number(&self) -> i32 {
        match self {
            Token::Number { value, .. } => *value,
            _ => 0,
        }
    }
    fn is_fixed_length_number(&self, n: usize) -> bool {
        matches!(self, Token::Number { length, .. } if *length == n)
    }
    fn is_symbol(&self, c: u8) -> bool {
        *self == Token::Symbol(c as u16)
    }
    fn is_ascii_sign(&self) -> bool {
        self.is_symbol(b'+') || self.is_symbol(b'-')
    }
    fn ascii_sign(&self) -> i32 {
        match self {
            Token::Symbol(c) => 44 - *c as i32,
            _ => 0,
        }
    }
    fn is_keyword_type(&self, t: KeywordType) -> bool {
        matches!(self, Token::Keyword { kind, .. } if *kind == t)
    }
    fn is_keyword_z(&self) -> bool {
        matches!(
            self,
            Token::Keyword {
                kind: KeywordType::TimeZoneName,
                value: 0,
                length: 1
            }
        )
    }
}

const KEYWORDS: &[([u8; 3], KeywordType, i32)] = &[
    (*b"jan", KeywordType::MonthName, 1),
    (*b"feb", KeywordType::MonthName, 2),
    (*b"mar", KeywordType::MonthName, 3),
    (*b"apr", KeywordType::MonthName, 4),
    (*b"may", KeywordType::MonthName, 5),
    (*b"jun", KeywordType::MonthName, 6),
    (*b"jul", KeywordType::MonthName, 7),
    (*b"aug", KeywordType::MonthName, 8),
    (*b"sep", KeywordType::MonthName, 9),
    (*b"oct", KeywordType::MonthName, 10),
    (*b"nov", KeywordType::MonthName, 11),
    (*b"dec", KeywordType::MonthName, 12),
    (*b"am\0", KeywordType::AmPm, 0),
    (*b"pm\0", KeywordType::AmPm, 12),
    (*b"ut\0", KeywordType::TimeZoneName, 0),
    (*b"utc", KeywordType::TimeZoneName, 0),
    (*b"z\0\0", KeywordType::TimeZoneName, 0),
    (*b"gmt", KeywordType::TimeZoneName, 0),
    (*b"cdt", KeywordType::TimeZoneName, -5),
    (*b"cst", KeywordType::TimeZoneName, -6),
    (*b"edt", KeywordType::TimeZoneName, -4),
    (*b"est", KeywordType::TimeZoneName, -5),
    (*b"mdt", KeywordType::TimeZoneName, -6),
    (*b"mst", KeywordType::TimeZoneName, -7),
    (*b"pdt", KeywordType::TimeZoneName, -7),
    (*b"pst", KeywordType::TimeZoneName, -8),
    (*b"t\0\0", KeywordType::TimeSeparator, 0),
];

fn keyword_lookup(prefix: &[u32; 3], len: usize) -> (KeywordType, i32) {
    for (word, kind, value) in KEYWORDS {
        let matches = (0..3).all(|j| prefix[j] == word[j] as u32);
        if matches && (len <= 3 || *kind == KeywordType::MonthName) {
            return (*kind, *value);
        }
    }
    (KeywordType::Invalid, 0)
}

/// Whitespace for the date tokenizer. Measured on Node 16.14.2: only TAB..CR and SPACE; NBSP, BOM,
/// U+2028 etc. are read as (garbage) word characters.
fn is_white_space(c: u32) -> bool {
    matches!(c, 0x09..=0x0D | 0x20)
}

struct Reader<'a> {
    s: &'a [u16],
    index: usize,
    ch: u32, // 0 at end of input, like V8
}

impl<'a> Reader<'a> {
    fn new(s: &'a [u16]) -> Self {
        let mut r = Reader { s, index: 0, ch: 0 };
        r.ch = r.at(0);
        r
    }
    fn at(&self, i: usize) -> u32 {
        if i < self.s.len() {
            self.s[i] as u32
        } else {
            0
        }
    }
    fn next(&mut self) {
        self.index += 1;
        self.ch = self.at(self.index);
    }
    fn position(&self) -> usize {
        self.index
    }
    /// A NUL character ends the input, like the real end (V8 checks `ch_ == 0`).
    fn is_end(&self) -> bool {
        self.ch == 0
    }
    fn is_ascii_digit(&self) -> bool {
        (b'0' as u32..=b'9' as u32).contains(&self.ch)
    }
    fn is_ascii_alpha_or_above(&self) -> bool {
        self.ch >= b'A' as u32
    }
    fn skip(&mut self, c: u8) -> bool {
        if self.ch == c as u32 {
            self.next();
            true
        } else {
            false
        }
    }
    fn read_unsigned_numeral(&mut self) -> i32 {
        let mut n: i32 = 0;
        let mut i = 0;
        while self.ch == b'0' as u32 {
            self.next();
        }
        while self.is_ascii_digit() {
            if i < 9 {
                n = n * 10 + (self.ch - b'0' as u32) as i32;
            }
            i += 1;
            self.next();
        }
        n
    }
    fn read_word(&mut self, prefix: &mut [u32; 3]) -> usize {
        let mut len = 0;
        while self.is_ascii_alpha_or_above() && !is_white_space(self.ch) {
            if len < 3 {
                prefix[len] = self.ch | 0x20;
            }
            self.next();
            len += 1;
        }
        len
    }
    fn skip_white_space(&mut self) -> bool {
        if is_white_space(self.ch) {
            self.next();
            true
        } else {
            false
        }
    }
    fn skip_parentheses(&mut self) -> bool {
        if self.ch != b'(' as u32 {
            return false;
        }
        let mut balance = 0;
        loop {
            if self.ch == b')' as u32 {
                balance -= 1;
            } else if self.ch == b'(' as u32 {
                balance += 1;
            }
            self.next();
            if !(balance > 0 && self.ch != 0) {
                break;
            }
        }
        true
    }
}

struct Tokenizer<'a> {
    input: Reader<'a>,
    next: Token,
}

impl<'a> Tokenizer<'a> {
    fn new(s: &'a [u16]) -> Self {
        let mut t = Tokenizer {
            input: Reader::new(s),
            next: Token::EndOfInput,
        };
        t.next = t.scan();
        t
    }
    fn next(&mut self) -> Token {
        let old = self.next;
        self.next = self.scan();
        old
    }
    fn peek(&self) -> Token {
        self.next
    }
    fn skip_symbol(&mut self, c: u8) -> bool {
        if self.next.is_symbol(c) {
            self.next();
            true
        } else {
            false
        }
    }
    fn scan(&mut self) -> Token {
        let pre = self.input.position();
        if self.input.is_end() {
            return Token::EndOfInput;
        }
        if self.input.is_ascii_digit() {
            let n = self.input.read_unsigned_numeral();
            return Token::Number {
                value: n,
                length: self.input.position() - pre,
            };
        }
        for &c in b":-+.)" {
            if self.input.skip(c) {
                return Token::Symbol(c as u16);
            }
        }
        if self.input.is_ascii_alpha_or_above() && !is_white_space(self.input.ch) {
            let mut prefix = [0u32; 3];
            let len = self.input.read_word(&mut prefix);
            let (kind, value) = keyword_lookup(&prefix, len);
            return Token::Keyword {
                kind,
                value,
                length: len,
            };
        }
        if self.input.skip_white_space() {
            return Token::WhiteSpace;
        }
        if self.input.skip_parentheses() {
            return Token::Unknown;
        }
        self.input.next();
        Token::Unknown
    }
}

fn between(x: i32, lo: i32, hi: i32) -> bool {
    lo <= x && x <= hi
}

struct DayComposer {
    comp: [i32; 3],
    index: usize,
    named_month: i32,
    is_iso_date: bool,
}

impl DayComposer {
    fn is_empty(&self) -> bool {
        self.index == 0
    }
    fn add(&mut self, n: i32) -> bool {
        if self.index < 3 {
            self.comp[self.index] = n;
            self.index += 1;
            true
        } else {
            false
        }
    }
    fn is_month(x: i32) -> bool {
        between(x, 1, 12)
    }
    fn is_day(x: i32) -> bool {
        between(x, 1, 31)
    }
    fn write(&mut self, out: &mut [f64; 8]) -> bool {
        if self.index < 1 {
            return false;
        }
        while self.index < 3 {
            self.comp[self.index] = 1;
            self.index += 1;
        }
        let mut year = 0; // default year is 0 (=> 2000) for KJS compatibility
        let month;
        let day;
        if self.named_month == NONE {
            if self.is_iso_date || (self.index == 3 && !Self::is_day(self.comp[0])) {
                year = self.comp[0];
                month = self.comp[1];
                day = self.comp[2];
            } else {
                month = self.comp[0];
                day = self.comp[1];
                if self.index == 3 {
                    year = self.comp[2];
                }
            }
        } else {
            month = self.named_month;
            if self.index == 1 {
                day = self.comp[0];
            } else if !Self::is_day(self.comp[0]) {
                year = self.comp[0];
                day = self.comp[1];
            } else {
                day = self.comp[0];
                year = self.comp[1];
            }
        }
        if !self.is_iso_date {
            if between(year, 0, 49) {
                year += 2000;
            } else if between(year, 50, 99) {
                year += 1900;
            }
        }
        // Smi::IsValid(year) always holds for values that came from 9-digit numerals.
        if !Self::is_month(month) || !Self::is_day(day) {
            return false;
        }
        out[YEAR] = year as f64;
        out[MONTH] = (month - 1) as f64;
        out[DAY] = day as f64;
        true
    }
}

struct TimeComposer {
    comp: [i32; 4],
    index: usize,
    hour_offset: i32,
}

impl TimeComposer {
    fn is_empty(&self) -> bool {
        self.index == 0
    }
    fn is_expecting(&self, n: i32) -> bool {
        (self.index == 1 && is_minute(n)) || (self.index == 2 && is_second(n)) || (self.index == 3 && is_millisecond(n))
    }
    fn add(&mut self, n: i32) -> bool {
        if self.index < 4 {
            self.comp[self.index] = n;
            self.index += 1;
            true
        } else {
            false
        }
    }
    fn add_final(&mut self, n: i32) -> bool {
        if !self.add(n) {
            return false;
        }
        while self.index < 4 {
            self.comp[self.index] = 0;
            self.index += 1;
        }
        true
    }
    fn write(&mut self, out: &mut [f64; 8]) -> bool {
        while self.index < 4 {
            self.comp[self.index] = 0;
            self.index += 1;
        }
        let [mut hour, minute, second, millisecond] = self.comp;
        if self.hour_offset != NONE {
            if !between(hour, 0, 12) {
                return false;
            }
            hour %= 12;
            hour += self.hour_offset;
        }
        if !between(hour, 0, 23) || !is_minute(minute) || !is_second(second) || !is_millisecond(millisecond) {
            // A 24th hour is allowed if minutes, seconds, and milliseconds are 0.
            if hour != 24 || minute != 0 || second != 0 || millisecond != 0 {
                return false;
            }
        }
        out[HOUR] = hour as f64;
        out[MINUTE] = minute as f64;
        out[SECOND] = second as f64;
        out[MILLISECOND] = millisecond as f64;
        true
    }
}

fn is_minute(x: i32) -> bool {
    between(x, 0, 59)
}
fn is_second(x: i32) -> bool {
    between(x, 0, 59)
}
fn is_hour(x: i32) -> bool {
    between(x, 0, 23)
}
fn is_millisecond(x: i32) -> bool {
    between(x, 0, 999)
}

struct TimeZoneComposer {
    sign: i32,
    hour: i32,
    minute: i32,
}

impl TimeZoneComposer {
    fn set(&mut self, offset_in_hours: i32) {
        self.sign = if offset_in_hours < 0 { -1 } else { 1 };
        self.hour = offset_in_hours * self.sign;
        self.minute = 0;
    }
    fn set_sign(&mut self, sign: i32) {
        self.sign = if sign < 0 { -1 } else { 1 };
    }
    fn is_expecting(&self, n: i32) -> bool {
        self.hour != NONE && self.minute == NONE && is_minute(n)
    }
    fn is_utc(&self) -> bool {
        self.hour == 0 && self.minute == 0
    }
    fn is_empty(&self) -> bool {
        self.hour == NONE
    }
    fn write(&mut self, out: &mut [f64; 8]) -> bool {
        if self.sign != NONE {
            if self.hour == NONE {
                self.hour = 0;
            }
            if self.minute == NONE {
                self.minute = 0;
            }
            // Unsigned 32-bit arithmetic, as in V8.
            let total = (self.hour as u32)
                .wrapping_mul(3600)
                .wrapping_add((self.minute as u32).wrapping_mul(60));
            if total > i32::MAX as u32 {
                return false;
            }
            let mut total = total as i32;
            if self.sign < 0 {
                total = -total;
            }
            out[UTC_OFFSET] = total as f64;
        } else {
            out[UTC_OFFSET] = f64::NAN;
        }
        true
    }
}

const YEAR: usize = 0;
const MONTH: usize = 1;
const DAY: usize = 2;
const HOUR: usize = 3;
const MINUTE: usize = 4;
const SECOND: usize = 5;
const MILLISECOND: usize = 6;
const UTC_OFFSET: usize = 7;

fn read_milliseconds(token: Token) -> i32 {
    let (mut number, mut length) = match token {
        Token::Number { value, length } => (value, length),
        _ => (0, 0),
    };
    if length < 3 {
        if length == 1 {
            number *= 100;
        } else if length == 2 {
            number *= 10;
        }
    } else if length > 3 {
        if length > 9 {
            length = 9;
        }
        let mut factor = 1;
        loop {
            factor *= 10;
            length -= 1;
            if length <= 3 {
                break;
            }
        }
        number /= factor;
    }
    number
}

fn parse_es5_date_time(
    scanner: &mut Tokenizer,
    day: &mut DayComposer,
    time: &mut TimeComposer,
    tz: &mut TimeZoneComposer,
) -> Token {
    // Parse mandatory date: [('-'|'+')yy]yyyy[':'MM[':'DD]]
    if scanner.peek().is_ascii_sign() {
        let sign_token = scanner.next();
        if !scanner.peek().is_fixed_length_number(6) {
            return sign_token;
        }
        let sign = sign_token.ascii_sign();
        let year = scanner.next().number();
        if sign < 0 && year == 0 {
            return sign_token;
        }
        day.add(sign * year);
    } else if scanner.peek().is_fixed_length_number(4) {
        let n = scanner.next().number();
        day.add(n);
    } else {
        return scanner.next();
    }
    if scanner.skip_symbol(b'-') {
        if !scanner.peek().is_fixed_length_number(2) || !DayComposer::is_month(scanner.peek().number()) {
            return scanner.next();
        }
        let n = scanner.next().number();
        day.add(n);
        if scanner.skip_symbol(b'-') {
            if !scanner.peek().is_fixed_length_number(2) || !DayComposer::is_day(scanner.peek().number()) {
                return scanner.next();
            }
            let n = scanner.next().number();
            day.add(n);
        }
    }
    // Check for optional time: 'T'HH':'mm[':'ss['.'sss]]Z
    if !scanner.peek().is_keyword_type(KeywordType::TimeSeparator) {
        if scanner.peek() != Token::EndOfInput {
            return scanner.next();
        }
    } else {
        // ES5 Date Time String time part is present.
        scanner.next();
        if !scanner.peek().is_fixed_length_number(2) || !between(scanner.peek().number(), 0, 24) {
            return Token::Invalid;
        }
        // Allow 24:00[:00[.000]], but no other time starting with 24.
        let hour_is_24 = scanner.peek().number() == 24;
        let n = scanner.next().number();
        time.add(n);
        if !scanner.skip_symbol(b':') {
            return Token::Invalid;
        }
        if !scanner.peek().is_fixed_length_number(2)
            || !is_minute(scanner.peek().number())
            || (hour_is_24 && scanner.peek().number() > 0)
        {
            return Token::Invalid;
        }
        let n = scanner.next().number();
        time.add(n);
        if scanner.skip_symbol(b':') {
            if !scanner.peek().is_fixed_length_number(2)
                || !is_second(scanner.peek().number())
                || (hour_is_24 && scanner.peek().number() > 0)
            {
                return Token::Invalid;
            }
            let n = scanner.next().number();
            time.add(n);
            if scanner.skip_symbol(b'.') {
                if !scanner.peek().is_number() || (hour_is_24 && scanner.peek().number() > 0) {
                    return Token::Invalid;
                }
                // Allow more or less than the mandated three digits.
                let ms = read_milliseconds(scanner.next());
                time.add(ms);
            }
        }
        // Check for optional timezone designation: 'Z' | ('+'|'-')hh':'mm
        if scanner.peek().is_keyword_z() {
            scanner.next();
            tz.set(0);
        } else if scanner.peek().is_symbol(b'+') || scanner.peek().is_symbol(b'-') {
            let s = if scanner.next().is_symbol(b'+') { 1 } else { -1 };
            tz.set_sign(s);
            if scanner.peek().is_fixed_length_number(4) {
                // hhmm extension syntax.
                let hourmin = scanner.next().number();
                let hour = hourmin / 100;
                let min = hourmin % 100;
                if !is_hour(hour) || !is_minute(min) {
                    return Token::Invalid;
                }
                tz.hour = hour;
                tz.minute = min;
            } else {
                if !scanner.peek().is_fixed_length_number(2) || !is_hour(scanner.peek().number()) {
                    return Token::Invalid;
                }
                tz.hour = scanner.next().number();
                if !scanner.skip_symbol(b':') {
                    return Token::Invalid;
                }
                if !scanner.peek().is_fixed_length_number(2) || !is_minute(scanner.peek().number()) {
                    return Token::Invalid;
                }
                tz.minute = scanner.next().number();
            }
        }
        if scanner.peek() != Token::EndOfInput {
            return Token::Invalid;
        }
    }
    // Successfully parsed ES5 Date Time String. Date-only forms are UTC, date-time forms local.
    if tz.is_empty() && time.is_empty() {
        tz.set(0);
    }
    day.is_iso_date = true;
    Token::EndOfInput
}

/// DateParser::Parse. Fills year, month (0-based), day, hour, minute, second, ms, UTC offset (s; NaN = local).
fn parse(units: &[u16], out: &mut [f64; 8]) -> bool {
    let mut scanner = Tokenizer::new(units);
    let mut tz = TimeZoneComposer {
        sign: NONE,
        hour: NONE,
        minute: NONE,
    };
    let mut time = TimeComposer {
        comp: [0; 4],
        index: 0,
        hour_offset: NONE,
    };
    let mut day = DayComposer {
        comp: [0; 3],
        index: 0,
        named_month: NONE,
        is_iso_date: false,
    };

    let next_unhandled = parse_es5_date_time(&mut scanner, &mut day, &mut time, &mut tz);
    if next_unhandled == Token::Invalid {
        return false;
    }
    let mut has_read_number = !day.is_empty();
    let mut token = next_unhandled;
    while token != Token::EndOfInput {
        match token {
            Token::Number { value: n, .. } => {
                has_read_number = true;
                if scanner.skip_symbol(b':') {
                    if scanner.skip_symbol(b':') {
                        // n + "::"
                        if !time.is_empty() {
                            return false;
                        }
                        time.add(n);
                        time.add(0);
                    } else {
                        // n + ":"
                        if !time.add(n) {
                            return false;
                        }
                        if scanner.peek().is_symbol(b'.') {
                            scanner.next();
                        }
                    }
                } else if scanner.skip_symbol(b'.') && time.is_expecting(n) {
                    // V8 consumes the '.' even when the time is not expecting n.
                    time.add(n);
                    if !scanner.peek().is_number() {
                        return false;
                    }
                    let ms = read_milliseconds(scanner.next());
                    if ms < 0 {
                        return false;
                    }
                    time.add_final(ms);
                } else if tz.is_expecting(n) {
                    tz.minute = n;
                } else if time.is_expecting(n) {
                    time.add_final(n);
                    // Require end, white space, "Z", "+" or "-" immediately after finalizing time.
                    let peek = scanner.peek();
                    if peek != Token::EndOfInput
                        && peek != Token::WhiteSpace
                        && !peek.is_keyword_z()
                        && !peek.is_ascii_sign()
                    {
                        return false;
                    }
                } else {
                    if !day.add(n) {
                        return false;
                    }
                    scanner.skip_symbol(b'-');
                }
            }
            Token::Keyword { kind, value, .. } => {
                if kind == KeywordType::AmPm && !time.is_empty() {
                    time.hour_offset = value;
                } else if kind == KeywordType::MonthName {
                    day.named_month = value;
                    scanner.skip_symbol(b'-');
                } else if kind == KeywordType::TimeZoneName && has_read_number {
                    tz.set(value);
                } else {
                    // Garbage words are illegal if a number has been read.
                    if has_read_number {
                        return false;
                    }
                    // The first number has to be separated from garbage words by whitespace or other separators.
                    if scanner.peek().is_number() {
                        return false;
                    }
                }
            }
            t if t.is_ascii_sign() && (tz.is_utc() || !time.is_empty()) => {
                // Parse UTC offset (only after UTC or time).
                tz.set_sign(t.ascii_sign());
                // The following number may be empty.
                let mut n = 0;
                let mut length = 0;
                if scanner.peek().is_number() {
                    let num = scanner.next();
                    if let Token::Number { value, length: l } = num {
                        n = value;
                        length = l;
                    }
                }
                has_read_number = true;
                if scanner.peek().is_symbol(b':') {
                    tz.hour = n;
                    tz.minute = NONE;
                } else if length == 2 || length == 1 {
                    // Handle time zones like GMT-8
                    tz.hour = n;
                    tz.minute = 0;
                } else if length == 4 || length == 3 {
                    // Handle time zones like GMT-0800
                    tz.hour = n / 100;
                    tz.minute = n % 100;
                } else {
                    // No need to accept time zones like GMT-12345
                    return false;
                }
            }
            t if (t.is_ascii_sign() || t.is_symbol(b')')) && has_read_number => {
                // Extra sign or ')' is illegal if a number has been read.
                return false;
            }
            _ => {
                // Ignore other characters and whitespace.
            }
        }
        token = scanner.next();
    }
    day.write(out) && time.write(out) && tz.write(out)
}

const MS_PER_DAY: f64 = 86_400_000.0;
const MAX_TIME_MS: f64 = 8.64e15;
const MAX_TIME_BEFORE_UTC_MS: f64 = 8.64e15 + 864_000_000.0;

/// V8 MakeDay (src/date/date.cc).
fn make_day(year: f64, month: f64, date: f64) -> f64 {
    if (-1_000_000.0..=1_000_000.0).contains(&year)
        && (-10_000_000.0..=10_000_000.0).contains(&month)
        && date.is_finite()
    {
        let mut y = year as i64;
        let mut m = month as i64;
        y += m / 12;
        m %= 12;
        if m < 0 {
            m += 12;
            y -= 1;
        }
        const YEAR_DELTA: i64 = 399_999;
        const BASE_DAY: i64 =
            365 * (1970 + YEAR_DELTA) + (1970 + YEAR_DELTA) / 4 - (1970 + YEAR_DELTA) / 100 + (1970 + YEAR_DELTA) / 400;
        let mut day_from_year =
            365 * (y + YEAR_DELTA) + (y + YEAR_DELTA) / 4 - (y + YEAR_DELTA) / 100 + (y + YEAR_DELTA) / 400 - BASE_DAY;
        const NORMAL: [i64; 12] = [0, 31, 59, 90, 120, 151, 181, 212, 243, 273, 304, 334];
        const LEAP: [i64; 12] = [0, 31, 60, 91, 121, 152, 182, 213, 244, 274, 305, 335];
        if y % 4 != 0 || (y % 100 == 0 && y % 400 != 0) {
            day_from_year += NORMAL[m as usize];
        } else {
            day_from_year += LEAP[m as usize];
        }
        return (day_from_year - 1) as f64 + date.trunc();
    }
    f64::NAN
}

fn make_time(h: f64, m: f64, s: f64, ms: f64) -> f64 {
    h * 3_600_000.0 + m * 60_000.0 + s * 1000.0 + ms
}

fn time_clip(t: f64) -> f64 {
    if !t.is_finite() || t.abs() > MAX_TIME_MS {
        return f64::NAN;
    }
    t.trunc() + 0.0
}

/// `new Date(s).getTime()` for a string argument (NaN for an invalid date).
pub fn parse_date(s: &[u16]) -> f64 {
    let mut out = [0f64; 8];
    if !parse(s, &mut out) {
        return f64::NAN;
    }
    let day = make_day(out[YEAR], out[MONTH], out[DAY]);
    let time = make_time(out[HOUR], out[MINUTE], out[SECOND], out[MILLISECOND]);
    let mut date = day * MS_PER_DAY + time;
    if out[UTC_OFFSET].is_nan() {
        if !(-MAX_TIME_BEFORE_UTC_MS..=MAX_TIME_BEFORE_UTC_MS).contains(&date) {
            return f64::NAN;
        }
        // Local time is UTC (the process runs with TZ=UTC): no adjustment.
    } else {
        date -= out[UTC_OFFSET] * 1000.0;
        if !(-MAX_TIME_MS..=MAX_TIME_MS).contains(&date) {
            return f64::NAN;
        }
    }
    time_clip(date)
}

/// `new Date(v).getTime()` for any value (the one-argument Date constructor).
pub fn date_value(v: &JsValue) -> f64 {
    match v {
        JsValue::Str(s) => parse_date(&s.to_utf16()),
        JsValue::Arr(_) | JsValue::Obj(_) => parse_date(&to_js_string(v).to_utf16()),
        other => {
            let t = to_number(other);
            if !t.is_finite() || t.abs() > 8.64e15 {
                f64::NAN
            } else {
                t.trunc() + 0.0
            }
        }
    }
}

pub fn parse_date_str(s: &str) -> f64 {
    let units: Vec<u16> = s.encode_utf16().collect();
    parse_date(&units)
}

const WEEKDAYS: [&str; 7] = ["Sun", "Mon", "Tue", "Wed", "Thu", "Fri", "Sat"];
const MONTHS: [&str; 12] = [
    "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
];

/// Civil date from days since 1970-01-01 (proleptic Gregorian).
fn civil_from_days(z: i64) -> (i64, u32, u32) {
    let z = z + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = (doy - (153 * mp + 2) / 5 + 1) as u32;
    let m = if mp < 10 { mp + 3 } else { mp - 9 } as u32;
    (if m <= 2 { y + 1 } else { y }, m, d)
}

/// `new Date(t).toLocaleString()` in Node 16 with TZ=UTC and the en-US locale (loggit's timestamp):
/// "9/25/2025, 12:00:00 PM".
pub fn to_locale_string_en_us(t: f64) -> String {
    if t.is_nan() {
        return "Invalid Date".to_string();
    }
    let ms = t as i64;
    let (y, m, d) = civil_from_days(ms.div_euclid(86_400_000));
    let in_day = ms.rem_euclid(86_400_000);
    let (hh, mm, ss) = (in_day / 3_600_000, (in_day / 60_000) % 60, (in_day / 1000) % 60);
    let h12 = if hh % 12 == 0 { 12 } else { hh % 12 };
    format!(
        "{m}/{d}/{y}, {h12}:{mm:02}:{ss:02} {}",
        if hh < 12 { "AM" } else { "PM" }
    )
}

/// `Date.prototype.toUTCString()` for a time value (ms since epoch; NaN → "Invalid Date").
pub fn to_utc_string(t: f64) -> String {
    if t.is_nan() {
        return "Invalid Date".to_string();
    }
    let ms = t as i64;
    let days = ms.div_euclid(86_400_000);
    let in_day = ms.rem_euclid(86_400_000);
    let (y, m, d) = civil_from_days(days);
    let weekday = (days + 4).rem_euclid(7) as usize;
    let (hh, mm, ss) = (in_day / 3_600_000, (in_day / 60_000) % 60, (in_day / 1000) % 60);
    let year = if y < 0 {
        format!("-{:04}", -y)
    } else {
        format!("{:04}", y)
    }; // printf "%05d" / "%04d"
    format!(
        "{}, {:02} {} {} {:02}:{:02}:{:02} GMT",
        WEEKDAYS[weekday],
        d,
        MONTHS[(m - 1) as usize],
        year,
        hh,
        mm,
        ss
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn locale_strings_match_node_16_en_us_in_utc() {
        // Node v16.14.2, TZ=UTC: new Date(t).toLocaleString()
        for (t, want) in [
            (0.0, "1/1/1970, 12:00:00 AM"),
            (1758801600000.0, "9/25/2025, 12:00:00 PM"),
            (1758844805000.0, "9/26/2025, 12:00:05 AM"),
            (1759190399000.0, "9/29/2025, 11:59:59 PM"),
            (43200000.0, "1/1/1970, 12:00:00 PM"),
        ] {
            assert_eq!(to_locale_string_en_us(t), want);
        }
    }
}
