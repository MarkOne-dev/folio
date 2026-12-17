//! Presentation layer for `folio-vcs`: DTOs, syntactic validation, error mapping, and `VcsController`.

use std::path::Path;

use crate::application::commit_changes;
use crate::domain::{VcsError, VcsProvider};

/// Standardized presentation error for VCS operations.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VcsErrorDto {
    /// Machine-readable error kind.
    pub kind: &'static str,
    /// Human-readable message.
    pub message: String,
}

impl From<VcsError> for VcsErrorDto {
    fn from(err: VcsError) -> Self {
        let kind = match &err {
            VcsError::Io(_) => "io",
            VcsError::NotARepository(_) => "not_a_repository",
            VcsError::CommandFailed { .. } => "command_failed",
        };
        Self {
            kind,
            message: err.to_string(),
        }
    }
}

/// Request DTO for creating a commit.
#[derive(Debug, Clone)]
pub struct CommitRequest {
    /// Raw commit message.
    pub message: String,
}

impl CommitRequest {
    /// Performs syntactic validation on the commit message.
    ///
    /// # Errors
    /// Returns [`VcsErrorDto`] if `message` is empty or whitespace-only.
    pub fn normalized_message(&self) -> Result<&str, VcsErrorDto> {
        let trimmed = self.message.trim();
        if trimmed.is_empty() {
            return Err(VcsErrorDto {
                kind: "invalid_input",
                message: "commit message cannot be empty".to_owned(),
            });
        }
        Ok(trimmed)
    }
}

/// Presentation controller for VCS operations.
pub struct VcsController;

impl VcsController {
    /// Validates [`CommitRequest`] syntactically and invokes [`commit_changes`].
    ///
    /// # Errors
    /// Returns [`VcsErrorDto`] on invalid input or VCS failure.
    pub fn commit<P: VcsProvider>(
        provider: &P,
        repo_root: &Path,
        request: &CommitRequest,
    ) -> Result<String, VcsErrorDto> {
        let msg = request.normalized_message()?;
        commit_changes(provider, repo_root, msg).map_err(VcsErrorDto::from)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn commit_request_rejects_blank_message() {
        let req = CommitRequest {
            message: "   ".to_owned(),
        };
        assert!(req.normalized_message().is_err());
    }
}
