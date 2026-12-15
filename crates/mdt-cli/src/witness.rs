use super::{Request, absolute};
use anyhow::Result;
use std::path::PathBuf;

#[derive(clap::Subcommand)]
pub(super) enum Command {
    /// Inspect a witness descriptor. This does not trust or pin its key.
    Info { origin: String },
    /// Send a public post to the community witnesses pinned in a JSON policy.
    Submit {
        #[arg(value_name = "POST_ID")]
        id: String,
        #[arg(long, value_name = "FILE")]
        policy: PathBuf,
    },
    /// Fetch and retain witness receipts, or check existing local receipts.
    Check {
        #[arg(value_name = "POST_ID")]
        id: String,
        #[arg(long, value_name = "FILE")]
        policy: PathBuf,
        /// Only use saved receipts. Do not contact witnesses.
        #[arg(long)]
        offline: bool,
        /// Save the receipts in a new portable JSON file.
        #[arg(long, value_name = "PATH")]
        export: Option<PathBuf>,
        /// Report whether the required witnesses observed the post by this deadline.
        #[arg(long, value_name = "UNIX_SECONDS")]
        by: Option<u64>,
    },
    /// Verify a JSON receipt bundle offline against a local post and pinned policy.
    Verify {
        #[arg(value_name = "POST_ID")]
        id: String,
        #[arg(long, value_name = "FILE")]
        policy: PathBuf,
        #[arg(long, value_name = "FILE")]
        proof: PathBuf,
        /// Report whether the required witnesses observed the post by this deadline.
        #[arg(long, value_name = "UNIX_SECONDS")]
        by: Option<u64>,
    },
}

impl Command {
    pub(super) fn request(self) -> Result<Request> {
        Ok(match self {
            Self::Info { origin } => Request::WitnessInfo { origin },
            Self::Submit { id, policy } => Request::WitnessSubmit {
                id,
                policy: absolute(policy)?,
            },
            Self::Check {
                id,
                policy,
                offline,
                export,
                by,
            } => Request::WitnessCheck {
                id,
                policy: absolute(policy)?,
                offline,
                export: export.map(absolute).transpose()?,
                by,
            },
            Self::Verify {
                id,
                policy,
                proof,
                by,
            } => Request::WitnessVerify {
                id,
                policy: absolute(policy)?,
                proof: absolute(proof)?,
                by,
            },
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Cli;
    use clap::Parser;
    use serde_json::json;

    #[test]
    fn witness_check_maps_relative_paths_and_deadline_to_the_bridge() -> Result<()> {
        let cli = Cli::try_parse_from([
            "mdt",
            "witness",
            "check",
            &"b".repeat(64),
            "--policy",
            "pins.json",
            "--offline",
            "--export",
            "proof.json",
            "--by",
            "1234",
        ])?;
        let crate::Command::Witness { command } = cli.command else {
            panic!("Expected a witness command");
        };
        assert_eq!(
            serde_json::to_value(command.request()?)?,
            json!({
                "method": "witness_check",
                "id": "b".repeat(64),
                "offline": true,
                "policy": absolute("pins.json".into())?,
                "export": absolute("proof.json".into())?,
                "by": 1234
            })
        );
        Ok(())
    }

    #[test]
    fn witness_requires_explicit_policy_and_proof() {
        assert!(Cli::try_parse_from(["mdt", "witness", "submit", "id"]).is_err());
        assert!(
            Cli::try_parse_from(["mdt", "witness", "verify", "id", "--policy", "pins.json"])
                .is_err()
        );
    }
}
