use gpui_kit::Context;
use crate::shell::settings::views::SettingsCategory;
use crate::shell::FolioShell;
use crate::shell::settings::{bind_dropdown_ctx, bind_number, bind_switch};
use folio_settings::config::PreviewModePreference;
use folio_settings::i18n::LocalizedMessage;
use folio_settings::i18n::locales::keys;
use gpui_kit::component::setting::{
    NumberFieldOptions, SettingGroup, SettingItem, SettingPage,
};
use gpui_kit::component::Icon;
use gpui_kit::SharedString;


impl FolioShell {
    #[expect(clippy::too_many_lines)]
    pub(super) fn build_preview_page(&self, cx: &mut Context<Self>) -> SettingPage {
        let shell = cx.entity();
                    SettingPage::new(self.t(&LocalizedMessage::new(keys::SETTINGS_CAT_PREVIEW)))
                .icon(Icon::new(SettingsCategory::Preview.icon()))
                .groups([
                    SettingGroup::new()
                        .title("Behavior & Compilation")
                        .description("Preview pane placement, live compilation, and scroll sync")
                        .items([
                            SettingItem::new(
                                self.t(&LocalizedMessage::new(keys::SETTINGS_PREVIEW_MODE)),
                                bind_dropdown_ctx(
                                    &shell,
                                    vec![
                                        (
                                            SharedString::from("follow"),
                                            self.t(&LocalizedMessage::new(
                                                keys::SETTINGS_PREVIEW_MODE_FOLLOW_FOCUS,
                                            )),
                                        ),
                                        (
                                            SharedString::from("tabs"),
                                            self.t(&LocalizedMessage::new(
                                                keys::SETTINGS_PREVIEW_MODE_INDEPENDENT_TABS,
                                            )),
                                        ),
                                    ],
                                    false,
                                    |this| {
                                        if this.config.preview.mode
                                            == PreviewModePreference::FollowFocus
                                        {
                                            "follow".into()
                                        } else {
                                            "tabs".into()
                                        }
                                    },
                                    |this, val, _| {
                                        this.config.preview.mode = if val.as_ref() == "tabs" {
                                            PreviewModePreference::IndependentTabs
                                        } else {
                                            PreviewModePreference::FollowFocus
                                        };
                                        if this.config.preview.mode
                                            == PreviewModePreference::FollowFocus
                                        {
                                            this.pane_tree.remove_preview_tabs();
                                        }
                                    },
                                )
                                .default_value("follow"),
                            ),
                            SettingItem::new(
                                self.t(&LocalizedMessage::new(keys::SETTINGS_PREVIEW_OPEN_DEFAULT)),
                                bind_switch(
                                    &shell,
                                    |this| this.config.preview.open_by_default,
                                    |this, checked, _| {
                                        this.config.preview.open_by_default = checked;
                                        this.preview_open = checked;
                                    },
                                ),
                            ),
                            SettingItem::new(
                                self.t(&LocalizedMessage::new(keys::SETTINGS_PREVIEW_AUTO_COMPILE)),
                                bind_switch(
                                    &shell,
                                    |this| this.config.preview.auto_compile,
                                    |this, checked, _| this.config.preview.auto_compile = checked,
                                )
                                .default_value(true),
                            ),
                            SettingItem::new(
                                self.t(&LocalizedMessage::new(keys::SETTINGS_PREVIEW_DEBOUNCE)),
                                bind_number(
                                    &shell,
                                    NumberFieldOptions {
                                        min: 25.0,
                                        max: 1000.0,
                                        step: 25.0,
                                    },
                                    |this| f64::from(this.config.preview.debounce_ms),
                                    |this, val| {
                                        #[expect(
                                            clippy::cast_possible_truncation,
                                            clippy::cast_sign_loss
                                        )]
                                        {
                                            this.config.preview.debounce_ms =
                                                (val.round() as u32).clamp(25, 1000);
                                        }
                                    },
                                )
                                .default_value(200.0),
                            ),
                            SettingItem::new(
                                self.t(&LocalizedMessage::new(keys::SETTINGS_PREVIEW_SYNC_SCROLL)),
                                bind_switch(
                                    &shell,
                                    |this| this.config.preview.sync_scroll,
                                    |this, checked, _| this.config.preview.sync_scroll = checked,
                                )
                                .default_value(true),
                            ),
                        ]),
                    SettingGroup::new()
                        .title("Content & Typography")
                        .description("Markdown & Typst rendering options")
                        .items([
                            SettingItem::new(
                                self.t(&LocalizedMessage::new(keys::SETTINGS_PREVIEW_TYPST_BLOCKS)),
                                bind_switch(
                                    &shell,
                                    |this| this.config.preview.render_typst_blocks,
                                    |this, checked, cx| {
                                        this.config.preview.render_typst_blocks = checked;
                                        this.refresh_preview_for_active(cx);
                                    },
                                )
                                .default_value(true),
                            ),
                            SettingItem::new(
                                self.t(&LocalizedMessage::new(keys::SETTINGS_PREVIEW_HTML_BLOCKS)),
                                bind_switch(
                                    &shell,
                                    |this| this.config.preview.render_html_blocks,
                                    |this, checked, _| {
                                        this.config.preview.render_html_blocks = checked;
                                    },
                                )
                                .default_value(true),
                            ),
                            SettingItem::new(
                                self.t(&LocalizedMessage::new(
                                    keys::SETTINGS_PREVIEW_REMOTE_IMAGES,
                                )),
                                bind_switch(
                                    &shell,
                                    |this| this.config.preview.fetch_remote_images,
                                    |this, checked, _| {
                                        this.config.preview.fetch_remote_images = checked;
                                    },
                                )
                                .default_value(true),
                            ),
                            SettingItem::new(
                                self.t(&LocalizedMessage::new(
                                    keys::SETTINGS_PREVIEW_STRIP_PANDOC_ATTRS,
                                )),
                                bind_switch(
                                    &shell,
                                    |this| this.config.preview.strip_pandoc_image_attrs,
                                    |this, checked, _| {
                                        this.config.preview.strip_pandoc_image_attrs = checked;
                                    },
                                )
                                .default_value(true),
                            ),
                        ]),
                ])
    }
}
