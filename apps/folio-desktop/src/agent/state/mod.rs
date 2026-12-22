//! Presentation/application state for the Agent bounded context.

mod acp;
mod callbacks;
mod dispatch;
mod runtime;
mod skills_runtime;
mod voice_mentions;

pub(crate) use voice_mentions::{extract_at_mention_query, extract_slash_query};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum AgentSettingsTab {
    General,
    Providers,
    AcpRegistry,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(crate) enum SkillsSettingsTab {
    #[default]
    Installed,
    FolioOfficial,
    SkillsSh,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum SkillDetailState {
    Loading,
    Loaded(String),
    Unavailable(String),
}

