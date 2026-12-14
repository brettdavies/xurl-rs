//! How a command handler reports that it stopped.

use xdk::api::AuthPreflight;
use xdk::error::Error;

use crate::cli::envelope::Reason;
use crate::cli::hints::NextStep;

/// Why a handler returned early, as the runner sees it.
///
/// A handler that has already written the canonical envelope hands back only
/// the exit code, so the runner never prints a second error on top of it.
#[derive(Debug)]
pub(crate) enum Failure {
    /// A library error the runner still has to render.
    Error(Error),
    /// A request X answered 401 or 403, sent under a credential. The runner
    /// renders `error` as it does a [`Failure::Error`], and adds the
    /// credential and the step that gets it again when the refusal says the
    /// credential is what X refused.
    Rejected {
        /// What X answered.
        error: Error,
        /// The credential the request was sent with.
        credential: Box<AuthPreflight>,
    },
    /// An argument the handler refused. The runner renders `error` with the
    /// help of the command the invocation names as its step; `reason` is
    /// the refusal's own name when it has one apart from the error's kind.
    Refused {
        /// What was refused, as the message says it.
        error: Error,
        /// The reason the envelope carries in place of the error's kind.
        reason: Option<Reason>,
    },
    /// A destructive command that ran without its confirmation. The value
    /// names what it would have destroyed; the runner renders it with the
    /// invocation that confirms.
    Unconfirmed(serde_json::Value),
    /// A destructive command whose prompt the person answered no. Nothing
    /// changed; the value is the context the prompt asked about, which the
    /// runner puts in the cancelled document.
    Declined(serde_json::Value),
    /// A dry run whose real run would end on a [`Failure::Error`]: its
    /// credentials, a saved flow, or an input it reports that way. Nothing
    /// failed, and the run exits 0: the runner prints the dry-run envelope
    /// from `ctx` and `error`, with the step the real run's error would
    /// carry, which only the runner can choose.
    DryRunRefusal {
        /// The command's dry-run context.
        ctx: serde_json::Value,
        /// What the real run would fail with.
        error: Error,
    },
    /// A dry run whose arguments the command refused, as [`Failure::Refused`]
    /// refuses them in the real run. The run exits 0, and the runner prints
    /// the dry-run envelope with the step that refusal carries.
    DryRunInvalid {
        /// The command's dry-run context.
        ctx: serde_json::Value,
        /// What the real run would refuse with.
        error: Error,
    },
    /// A wait on processing that ended in `error` after `xr media upload`
    /// finished the upload. Stdout carries no result, so the runner renders
    /// the error as [`Failure::Error`] would and names the media as well.
    AfterUpload {
        /// What ended the wait.
        error: Error,
        /// The media the completed upload produced.
        media_id: String,
        /// The deadline of the wait that ended.
        waited: std::time::Duration,
    },
    /// A sign-in that saved its login and then could not record the owner
    /// `--owner` named. The runner renders `error` as [`Failure::Error`]
    /// would, says the login is saved, and gives `step`, which records the
    /// owner without signing in again.
    OwnerUnrecorded {
        /// Why the owner is not recorded.
        error: Error,
        /// The command that records it.
        step: Box<NextStep>,
        /// The stored credential X refused at the owner lookup, whose own
        /// step then answers the run in place of `step`.
        refused: Option<Box<AuthPreflight>>,
        /// What the sign-in saved and what it left unchanged.
        sentence: String,
    },
    /// The handler wrote the envelope itself; only the exit code remains.
    Emitted {
        /// Exit code the process surfaces.
        exit_code: i32,
    },
}

impl Failure {
    /// An argument refused under the error's own reason.
    pub(crate) fn refused(error: Error) -> Self {
        Self::Refused {
            error,
            reason: None,
        }
    }

    /// The failure of a request that went out under `credential`, when one
    /// was attached: a 401 or a 403 keeps it, and any other error is as it was.
    pub(crate) fn of_request(error: Error, credential: Option<AuthPreflight>) -> Self {
        match (error, credential) {
            (
                error @ Error::Api {
                    status: 401 | 403, ..
                },
                Some(credential),
            ) => Self::Rejected {
                error,
                credential: Box::new(credential),
            },
            (error, _) => Self::Error(error),
        }
    }
}

impl From<Error> for Failure {
    fn from(error: Error) -> Self {
        Self::Error(error)
    }
}

/// The result every command handler returns.
pub(crate) type CommandResult<T = ()> = std::result::Result<T, Failure>;
