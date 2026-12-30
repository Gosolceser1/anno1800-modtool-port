//! `filedb` command handler: convert FileDB documents to/from raw hex XML and
//! apply FileDBReader interpreter rules.

use std::fs;

use anyhow::{Context, Result, anyhow};
use modtool_formats::filedb::FileDbDocument;
use modtool_formats::filedb_interp::Interpreter;

use crate::cli::{FiledbArgs, FiledbCommand};
use crate::support::output::write_output;

pub(crate) fn run(args: &FiledbArgs) -> Result<()> {
    match &args.command {
        FiledbCommand::ToXml {
            file,
            out,
            overwrite,
        } => {
            let data =
                fs::read(file).with_context(|| format!("cannot read FileDB {}", file.display()))?;
            let document = FileDbDocument::parse(&data)
                .with_context(|| format!("cannot parse FileDB {}", file.display()))?;
            let xml = document
                .to_hex_xml()
                .with_context(|| format!("cannot render {} as raw hex XML", file.display()))?;
            if let Some(out) = out {
                write_output(out, xml.as_bytes(), *overwrite)
                    .with_context(|| format!("cannot write XML {}", out.display()))?;
                println!("wrote FileDB raw hex XML: {}", out.display());
            } else {
                print!("{xml}");
            }
        }
        FiledbCommand::FromXml {
            file,
            out,
            overwrite,
            version,
        } => {
            let xml = fs::read_to_string(file)
                .with_context(|| format!("cannot read XML {}", file.display()))?;
            let document = FileDbDocument::from_hex_xml(&xml)
                .with_context(|| format!("cannot parse raw hex XML {}", file.display()))?;
            let version = modtool_formats::filedb::FileDbVersion::from_number(*version)
                .ok_or_else(|| anyhow!("unsupported FileDB version {version}"))?;
            let document = document.with_version(version);
            let binary = document
                .to_bytes()
                .with_context(|| format!("cannot serialize FileDB from {}", file.display()))?;
            write_output(out, &binary, *overwrite)
                .with_context(|| format!("cannot write FileDB {}", out.display()))?;
            println!(
                "wrote FileDB v{}: {} ({} bytes, {} nodes)",
                version.number(),
                out.display(),
                binary.len(),
                document.node_count
            );
        }
        FiledbCommand::Interpret {
            file,
            rules,
            out,
            overwrite,
        } => {
            let data =
                fs::read(file).with_context(|| format!("cannot read FileDB {}", file.display()))?;
            let document = FileDbDocument::parse(&data)
                .with_context(|| format!("cannot parse FileDB {}", file.display()))?;
            let rules_xml = fs::read_to_string(rules)
                .with_context(|| format!("cannot read interpreter rules {}", rules.display()))?;
            let interpreter = Interpreter::parse(&rules_xml)
                .with_context(|| format!("cannot parse interpreter rules {}", rules.display()))?;
            let xml = interpreter
                .interpret(&document)
                .with_context(|| format!("cannot interpret {}", file.display()))?;
            if let Some(out) = out {
                write_output(out, xml.as_bytes(), *overwrite)
                    .with_context(|| format!("cannot write interpreted XML {}", out.display()))?;
                println!("wrote interpreted FileDB XML: {}", out.display());
            } else {
                print!("{xml}");
            }
        }
        FiledbCommand::Export {
            file,
            rules,
            out,
            overwrite,
            version,
        } => {
            let xml = fs::read_to_string(file)
                .with_context(|| format!("cannot read interpreted XML {}", file.display()))?;
            let rules_xml = fs::read_to_string(rules)
                .with_context(|| format!("cannot read interpreter rules {}", rules.display()))?;
            let interpreter = Interpreter::parse(&rules_xml)
                .with_context(|| format!("cannot parse interpreter rules {}", rules.display()))?;
            let version = modtool_formats::filedb::FileDbVersion::from_number(*version)
                .ok_or_else(|| anyhow!("unsupported FileDB version {version}"))?;
            let document = interpreter
                .export(&xml)
                .with_context(|| format!("cannot export interpreted XML {}", file.display()))?
                .with_version(version);
            let binary = document
                .to_bytes()
                .with_context(|| format!("cannot serialize FileDB from {}", file.display()))?;
            write_output(out, &binary, *overwrite)
                .with_context(|| format!("cannot write FileDB {}", out.display()))?;
            println!(
                "wrote FileDB v{}: {} ({} bytes, {} nodes)",
                version.number(),
                out.display(),
                binary.len(),
                document.node_count
            );
        }
    }
    Ok(())
}
