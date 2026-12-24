//! Agent panel UI components, types, and popovers.

mod composer;
mod main_panel;
mod menus;
mod messages;
mod pickers;
mod popovers;
mod threads_sidebar;
mod types;

pub use main_panel::{agent_feed_sync_signature, render_agent_panel};
pub use pickers::{render_acp_model_picker_popover, render_model_picker_popover};
pub use popovers::{MentionItemKind, filtered_mention_items, filtered_slash_commands};
pub use threads_sidebar::render_threads_sidebar_panel;
pub use types::{AgentChatEntry, AgentPanelCallbacks, AgentPanelLabels, AgentPanelState, AgentThread};
