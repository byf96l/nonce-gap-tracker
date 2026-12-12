use std::env;
use std::error::Error;
use std::fmt;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

#[derive(Debug, Clone, PartialEq, Eq)]
enum NonceError {
    Usage(String),
    Io { path: String, message: String },
    MissingField { line: usize, field: &'static str },
    InvalidNonce { line: usize, value: String },
    EmptyAddress,
}

impl fmt::Display for NonceError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            NonceError::Usage(message) => write!(f, "{message}"),
            NonceError::Io { path, message } => write!(f, "cannot read {path}: {message}"),
            NonceError::MissingField { line, field } => write!(f, "line {line}: missing {field}"),
            NonceError::InvalidNonce { line, value } => write!(f, "line {line}: invalid nonce {value:?}"),
            NonceError::EmptyAddress => write!(f, "address must not be empty"),
        }
    }
}

impl Error for NonceError {}

#[derive(Debug, Clone, PartialEq, Eq)]
struct TxRecord {
    address: String,
    nonce: u64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct NonceReport {
    address: String,
    nonces: Vec<u64>,
    duplicates: Vec<u64>,
    gaps: Vec<(u64, u64)>,
}

fn parse_args(args: &[String]) -> Result<(PathBuf, String), NonceError> {
    let mut path = None;
    let mut address = None;
    let mut index = 1;
    while index < args.len() {
        match args[index].as_str() {
            "--address" => {
                index += 1;
                let value = args.get(index).ok_or_else(|| {
                    NonceError::Usage("--address needs a value".to_string())
                })?;
                address = Some(value.clone());
            }
            "--help" | "-h" => {
                return Err(NonceError::Usage(
                    "usage: nonces <txs.jsonl> --address <0x...>".to_string(),
                ));
            }
            value if value.starts_with('-') => {
                return Err(NonceError::Usage(format!("unknown flag: {value}")));
            }
            value => {
                if path.is_some() {
                    return Err(NonceError::Usage("only one input file is accepted".to_string()));
                }
                path = Some(PathBuf::from(value));
            }
        }
        index += 1;
    }
    let path = path.ok_or_else(|| NonceError::Usage("missing input file".to_string()))?;
    let address = address.ok_or_else(|| NonceError::Usage("missing --address".to_string()))?;
    if address.trim().is_empty() {
        return Err(NonceError::EmptyAddress);
    }
    Ok((path, address))
}

fn field_value<'a>(line: &'a str, key: &str) -> Option<&'a str> {
    let quote = '"';
    let needle = format!("{quote}{key}{quote}");
    let start = line.find(&needle)? + needle.len();
    let rest = &line[start..];
    let colon = rest.find(':')?;
    Some(rest[colon + 1..].trim_start())
}

fn extract_string(line: &str, key: &str) -> Option<String> {
    let value = field_value(line, key)?;
    let value = value.strip_prefix('"')?;
    let end = value.find('"')?;
    Some(value[..end].to_string())
}

fn extract_number_text(line: &str, key: &str) -> Option<String> {
    let value = field_value(line, key)?;
    Some(value.chars().take_while(|c| c.is_ascii_digit()).collect())
}

fn parse_record(line: &str, line_no: usize) -> Result<TxRecord, NonceError> {
    let address = extract_string(line, "address").ok_or(NonceError::MissingField {
        line: line_no,
        field: "address",
    })?;
    let nonce_text = extract_number_text(line, "nonce").ok_or(NonceError::MissingField {
        line: line_no,
        field: "nonce",
    })?;
    let nonce = nonce_text.parse::<u64>().map_err(|_| NonceError::InvalidNonce {
        line: line_no,
        value: nonce_text,
    })?;
    Ok(TxRecord { address, nonce })
}

fn load_records(path: &Path) -> Result<Vec<TxRecord>, NonceError> {
    let text = fs::read_to_string(path).map_err(|error| NonceError::Io {
        path: path.display().to_string(),
        message: error.to_string(),
    })?;
    let mut records = Vec::new();
    for (index, line) in text.lines().enumerate() {
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }
        records.push(parse_record(trimmed, index + 1)?);
    }
    Ok(records)
}

fn analyze(records: &[TxRecord], address: &str) -> NonceReport {
    let mut nonces: Vec<u64> = records
        .iter()
        .filter(|record| record.address.eq_ignore_ascii_case(address))
        .map(|record| record.nonce)
        .collect();
    nonces.sort_unstable();
    let mut unique = Vec::new();
    let mut duplicates = Vec::new();
    for nonce in nonces {
        if unique.last() == Some(&nonce) {
            if duplicates.last() != Some(&nonce) {
                duplicates.push(nonce);
            }
        } else {
            unique.push(nonce);
        }
    }
    let mut gaps = Vec::new();
    let mut expected = 0u64;
    for nonce in &unique {
        if *nonce > expected {
            gaps.push((expected, nonce - 1));
        }
        expected = nonce.saturating_add(1);
    }
    NonceReport {
        address: address.to_string(),
        nonces: unique,
        duplicates,
        gaps,
    }
}

fn run(args: &[String]) -> Result<(), NonceError> {
    let (path, address) = parse_args(args)?;
    let records = load_records(&path)?;
    let report = analyze(&records, &address);
    if report.nonces.is_empty() {
        println!("no transactions found for {}", report.address);
        return Ok(());
    }
    println!("address: {}", report.address);
    println!("observed nonces: {}", report.nonces.len());
    if report.duplicates.is_empty() {
        println!("duplicates: none");
    } else {
        println!("duplicates: {:?}", report.duplicates);
    }
    if report.gaps.is_empty() {
        println!("gaps: none");
    } else {
        for (start, end) in &report.gaps {
            if start == end {
                println!("gap: {start}");
            } else {
                println!("gap: {start}..={end}");
            }
        }
    }
    Ok(())
}

fn main() -> ExitCode {
    let args: Vec<String> = env::args().collect();
    match run(&args) {
        Ok(()) => ExitCode::SUCCESS,
        Err(NonceError::Usage(message)) => {
            eprintln!("{message}");
            ExitCode::from(2)
        }
        Err(error) => {
            eprintln!("error: {error}");
            ExitCode::FAILURE
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn args(items: &[&str]) -> Vec<String> {
        items.iter().map(|item| item.to_string()).collect()
    }

    #[test]
    fn parses_address_and_nonce() {
        let record = parse_record(r#"{"address":"0xabc","nonce":7}"#, 1).unwrap();
        assert_eq!(
            record,
            TxRecord {
                address: "0xabc".to_string(),
                nonce: 7,
            }
        );
    }

    #[test]
    fn rejects_missing_nonce() {
        let error = parse_record(r#"{"address":"0xabc"}"#, 3).unwrap_err();
        assert_eq!(
            error,
            NonceError::MissingField {
                line: 3,
                field: "nonce",
            }
        );
    }

    #[test]
    fn reports_gap_from_zero() {
        let records = vec![
            TxRecord {
                address: "0xabc".to_string(),
                nonce: 1,
            },
            TxRecord {
                address: "0xabc".to_string(),
                nonce: 3,
            },
        ];
        let report = analyze(&records, "0xabc");
        assert_eq!(report.gaps, vec![(0, 0), (2, 2)]);
    }

    #[test]
    fn ignores_other_addresses() {
        let records = vec![
            TxRecord {
                address: "0xabc".to_string(),
                nonce: 0,
            },
            TxRecord {
                address: "0xdef".to_string(),
                nonce: 5,
            },
        ];
        let report = analyze(&records, "0xabc");
        assert_eq!(report.nonces, vec![0]);
        assert!(report.gaps.is_empty());
    }

    #[test]
    fn reports_duplicates_once() {
        let records = vec![
            TxRecord {
                address: "0xabc".to_string(),
                nonce: 0,
            },
            TxRecord {
                address: "0xabc".to_string(),
                nonce: 0,
            },
            TxRecord {
                address: "0xabc".to_string(),
                nonce: 2,
            },
        ];
        let report = analyze(&records, "0xabc");
        assert_eq!(report.duplicates, vec![0]);
        assert_eq!(report.gaps, vec![(1, 1)]);
    }

    #[test]
    fn parses_cli_address() {
        let parsed = parse_args(&args(&["nonces", "txs.jsonl", "--address", "0xabc"])).unwrap();
        assert_eq!(parsed.0, PathBuf::from("txs.jsonl"));
        assert_eq!(parsed.1, "0xabc");
    }

    #[test]
    fn cli_requires_address() {
        let error = parse_args(&args(&["nonces", "txs.jsonl"])).unwrap_err();
        assert!(matches!(error, NonceError::Usage(_)));
    }
}
