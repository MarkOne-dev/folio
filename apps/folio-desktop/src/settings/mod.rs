//! Modular Settings UI built on `gpui_kit::component::setting::Settings` with typed
//! `FolioShell` binding helpers (no duplicated `Entity` clones per field).

pub(crate) mod onboarding;
mod pages;
pub(crate) mod state;
pub(crate) mod views;

pub(crate) use state::{FontPickerTarget, UiLocale};

use super::FolioShell;
use gpui_kit::component::setting::{NumberFieldOptions, SettingField, SettingItem};
use gpui_kit::{AnyElement, App, Context, Entity, SharedString};

/// Binds a boolean `FolioShell` field to a `SettingField<bool>` switch.
pub(super) fn bind_switch(
    shell: &Entity<FolioShell>,
    read: fn(&FolioShell) -> bool,
    write: fn(&mut FolioShell, bool, &mut Context<FolioShell>),
) -> SettingField<bool> {
    let r = shell.clone();
    let w = shell.clone();
    SettingField::switch(
        move |cx| read(r.read(cx)),
        move |checked, cx| {
            w.update(cx, |this, cx| {
                write(this, checked, cx);
                this.persist_config();
                cx.notify();
            });
        },
    )
}

/// Binds a `SharedString` `FolioShell` field to a `SettingField::dropdown` with `&mut Context<FolioShell>`.
pub(super) fn bind_dropdown_ctx(
    shell: &Entity<FolioShell>,
    options: Vec<(SharedString, SharedString)>,
    scrollable: bool,
    read: fn(&FolioShell) -> SharedString,
    write: fn(&mut FolioShell, SharedString, &mut Context<FolioShell>),
) -> SettingField<SharedString> {
    let r = shell.clone();
    let w = shell.clone();
    let getter = move |cx: &App| read(r.read(cx));
    let setter = move |val: SharedString, cx: &mut App| {
        w.update(cx, |this, cx| {
            write(this, val, cx);
            this.persist_config();
            cx.notify();
        });
    };
    if scrollable {
        SettingField::scrollable_dropdown(options, getter, setter)
    } else {
        SettingField::dropdown(options, getter, setter)
    }
}

/// Binds a numeric `FolioShell` field to `SettingField::number_input`.
pub(super) fn bind_number(
    shell: &Entity<FolioShell>,
    options: NumberFieldOptions,
    read: fn(&FolioShell) -> f64,
    write: fn(&mut FolioShell, f64),
) -> SettingField<f64> {
    let r = shell.clone();
    let w = shell.clone();
    SettingField::number_input(
        options,
        move |cx| read(r.read(cx)),
        move |val, cx| {
            w.update(cx, |this, cx| {
                write(this, val);
                this.persist_config();
                cx.notify();
            });
        },
    )
}

/// Wraps a custom `FolioShell` section renderer into a full-width `SettingItem`.
pub(super) fn custom_item(
    shell: &Entity<FolioShell>,
    render_fn: fn(&FolioShell, &mut Context<FolioShell>) -> AnyElement,
) -> SettingItem {
    let s = shell.clone();
    SettingItem::render(move |_, _, cx| s.update(cx, |this, cx| render_fn(this, cx)))
}
