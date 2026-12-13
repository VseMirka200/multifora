//! Test protocol: read scalar values in hexadecimal; print full fold as hex.
use std::io::{self, BufRead, Write};

fn main() -> io::Result<()> {
    let mut out = io::BufWriter::new(io::stdout().lock());
    for line in io::stdin().lock().lines() {
        let line = line?;
        let code = u32::from_str_radix(&line, 16).expect("hex scalar");
        let ch = char::from_u32(code).expect("Unicode scalar");
        let mut folded = String::new();
        multifora_core::unicode::push_casefold(ch, &mut folded);
        for (index, ch) in folded.chars().enumerate() {
            if index != 0 {
                write!(out, ",")?;
            }
            write!(out, "{:x}", u32::from(ch))?;
        }
        writeln!(out)?;
    }
    out.flush()
}
