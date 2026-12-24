//! Agent panel UI components, types, and popovers.

mod composer;
mod main_panel;
mod menus;
mod messages;
mod pickers;
mod popovers;
mod threads_sidebar;
mod types;

pub use composer::render_composer_and_meter;
pub use main_panel::{agent_feed_sync_signature, render_agent_feed_scroller, render_agent_panel};
pub use popovers::{MentionItemKind, filtered_mention_items, filtered_slash_commands};
pub use threads_sidebar::render_threads_sidebar_panel;
pub use types::{AgentChatEntry, AgentPanelCallbacks, AgentPanelLabels, AgentPanelState, AgentThread};
