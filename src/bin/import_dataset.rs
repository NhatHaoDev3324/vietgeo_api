use std::{env, ffi::OsString, path::PathBuf, process::ExitCode};
use url::Url;
use vietgeo_api::dataset::{
    ApplyExpectations, Effective, ImportOptions, ImportReport, apply, is_version_key, plan,
};

const USAGE: &str = "Usage:\n  import_dataset plan --data <dir> --version <key> [--effective-on YYYY-MM-DD --effective-source <https-url>]\n  import_dataset apply --data <dir> --version <key> --expect-active <none|version> --expect-sha256 <64 lowercase hex> [--effective-on YYYY-MM-DD --effective-source <https-url>]";

fn text(value: OsString) -> Result<String, &'static str> {
    value
        .into_string()
        .map_err(|_| "text arguments must be UTF-8")
}

fn effective_source(value: String) -> Result<String, &'static str> {
    Url::parse(&value)
        .ok()
        .filter(|url| {
            value.starts_with("https://")
                && !value.chars().any(char::is_whitespace)
                && url.host_str().is_some()
                && url.username().is_empty()
                && url.password().is_none()
        })
        .map(|_| value)
        .ok_or("--effective-source must be an HTTPS URL without credentials")
}

fn expected_hash(value: &str) -> Option<[u8; 32]> {
    fn digit(byte: u8) -> Option<u8> {
        match byte {
            b'0'..=b'9' => Some(byte - b'0'),
            b'a'..=b'f' => Some(byte - b'a' + 10),
            _ => None,
        }
    }
    if value.len() != 64 {
        return None;
    }
    let mut bytes = [0; 32];
    for (output, pair) in bytes.iter_mut().zip(value.as_bytes().chunks_exact(2)) {
        *output = (digit(pair[0])? << 4) | digit(pair[1])?;
    }
    Some(bytes)
}

fn parse(
    mut args: impl Iterator<Item = OsString>,
) -> Result<(ImportOptions, Option<ApplyExpectations>), &'static str> {
    let apply = match args.next().as_ref().and_then(|arg| arg.to_str()) {
        Some("plan") => false,
        Some("apply") => true,
        _ => return Err("expected plan or apply"),
    };
    let (mut data, mut version, mut date, mut source) = (None, None, None, None);
    let (mut active, mut sha256) = (None, None);
    while let Some(flag) = args.next() {
        let value = args
            .next()
            .filter(|value| !value.is_empty() && !value.as_encoded_bytes().starts_with(b"--"))
            .ok_or("flag value is missing")?;
        match flag.to_str() {
            Some("--data") if data.is_none() => data = Some(PathBuf::from(value)),
            Some("--version") if version.is_none() => {
                let value = text(value)?;
                if !is_version_key(&value) {
                    return Err("invalid --version key");
                }
                version = Some(value);
            }
            Some("--effective-on") if date.is_none() => {
                date = Some(
                    Effective::parse_date(&text(value)?)
                        .ok_or("--effective-on must be a calendar date in YYYY-MM-DD format")?,
                );
            }
            Some("--effective-source") if source.is_none() => {
                source = Some(effective_source(text(value)?)?)
            }
            Some("--expect-active") if apply && active.is_none() => {
                let value = text(value)?;
                active = Some(if value == "none" {
                    None
                } else if is_version_key(&value) {
                    Some(value)
                } else {
                    return Err("invalid --expect-active version");
                });
            }
            Some("--expect-sha256") if apply && sha256.is_none() => {
                sha256 = Some(
                    expected_hash(&text(value)?)
                        .ok_or("--expect-sha256 must be 64 lowercase hexadecimal characters")?,
                );
            }
            _ => return Err("unknown or repeated flag"),
        }
    }
    let effective = match (date, source) {
        (None, None) => None,
        (Some(on), Some(source)) => Some(Effective { on, source }),
        _ => return Err("--effective-on and --effective-source must be specified together"),
    };
    let options = ImportOptions {
        data: data.ok_or("--data is required")?,
        version: version.ok_or("--version is required")?,
        effective,
    };
    let expected = if apply {
        Some(ApplyExpectations {
            active: active.ok_or("--expect-active is required")?,
            sha256: sha256.ok_or("--expect-sha256 is required")?,
        })
    } else {
        None
    };
    Ok((options, expected))
}

fn emit(report: ImportReport) -> ExitCode {
    use std::io::{self, Write};
    let mut stdout = io::stdout().lock();
    if serde_json::to_writer(&mut stdout, &report).is_err() || writeln!(stdout).is_err() {
        eprintln!("failed to write JSON report");
        return ExitCode::FAILURE;
    }
    if let Some(error) = &report.error {
        eprintln!("{error}");
        ExitCode::FAILURE
    } else {
        ExitCode::SUCCESS
    }
}

#[tokio::main]
async fn main() -> ExitCode {
    match parse(env::args_os().skip(1)) {
        Ok((options, None)) => emit(plan(&options).await),
        Ok((options, Some(expected))) => emit(apply(&options, &expected).await),
        Err(error) => {
            eprintln!("{error}\n{USAGE}");
            ExitCode::from(2)
        }
    }
}
