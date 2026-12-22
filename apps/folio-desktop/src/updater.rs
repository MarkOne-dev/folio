//! In-app one-click self-updater UI wired to `folio-updater`.

use folio_updater::{
    ReleaseInfo, UpdateApplyOutcome, check_latest_release, download_and_apply_update,
};
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::notification::{Notification, NotificationType};
use gpui_kit::component::{Sizable as _, WindowExt as _};
use gpui_kit::{Anchor, Context, ElementId, IntoElement as _, Window};

use crate::shell::FolioShell;

struct AppUpdateNotification;

impl FolioShell {
    /// Checks GitHub Releases in the background and shows a one-click update notification if newer.
    pub(crate) fn check_for_updates(
        manual: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let current_version = env!("CARGO_PKG_VERSION");
        let task = cx
            .background_executor()
            .spawn(async move { check_latest_release(current_version) });

        cx.spawn_in(window, async move |shell, cx| {
            let result = task.await;
            let _ = shell.update_in(cx, |_, win, cx| match result {
                Ok(Some(release)) => Self::show_update_available_notification(&release, win, cx),
                Ok(None) if manual => {
                    let notification = Notification::new()
                        .id::<AppUpdateNotification>()
                        .with_type(NotificationType::Success)
                        .placement(Anchor::TopRight)
                        .title("Folio is up to date")
                        .message(format!("You are running the latest version (v{current_version})."));
                    win.push_notification(notification, cx);
                }
                Err(err) if manual => {
                    let notification = Notification::new()
                        .id::<AppUpdateNotification>()
                        .with_type(NotificationType::Error)
                        .placement(Anchor::TopRight)
                        .title("Update check failed")
                        .message(err.to_string());
                    win.push_notification(notification, cx);
                }
                Ok(None) | Err(_) => {}
            });
        })
        .detach();
    }

    fn show_update_available_notification(
        release: &ReleaseInfo,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let shell_for_apply = cx.weak_entity();
        let release_for_apply = release.clone();
        let version_label = release.version.clone();

        let notification = Notification::new()
            .id1::<AppUpdateNotification>(ElementId::Name(
                format!("folio-update-{}", release.version).into(),
            ))
            .with_type(NotificationType::Info)
            .placement(Anchor::TopRight)
            .autohide(false)
            .title(format!("Folio v{version_label} is available"))
            .message("Download, verify, and restart Folio automatically in one click.")
            .content(move |_, _, cx| {
                let notif_entity = cx.entity();
                Button::new("folio-update-later-btn")
                    .ghost()
                    .xsmall()
                    .label("Later")
                    .on_click(move |_, win, app| {
                        notif_entity.update(app, |notif, cx| notif.dismiss(win, cx));
                    })
                    .into_any_element()
            })
            .action(move |_, _, cx| {
                let shell_weak = shell_for_apply.clone();
                let rel = release_for_apply.clone();
                let notif_entity = cx.entity();
                Button::new("folio-update-apply-btn")
                    .primary()
                    .label("Update & Restart")
                    .on_click(move |_, win, app| {
                        let rel_clone = rel.clone();
                        let _ = shell_weak.update(app, |_, cx| {
                            Self::apply_one_click_update(rel_clone, win, cx);
                        });
                        notif_entity.update(app, |notif, cx| notif.dismiss(win, cx));
                    })
            });

        window.push_notification(notification, cx);
    }

    fn apply_one_click_update(
        release: ReleaseInfo,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let progress_notif = Notification::new()
            .id::<AppUpdateNotification>()
            .with_type(NotificationType::Info)
            .placement(Anchor::TopRight)
            .autohide(false)
            .title(format!("Updating to Folio v{}…", release.version))
            .message(format!("Downloading {}…", release.asset.name));
        window.push_notification(progress_notif, cx);

        let task = cx
            .background_executor()
            .spawn(async move { download_and_apply_update(&release) });

        cx.spawn_in(window, async move |shell, cx| {
            let outcome = task.await;
            let _ = shell.update_in(cx, |_, win, cx| match outcome {
                Ok(UpdateApplyOutcome::Relaunching) => {
                    cx.quit();
                }
                Err(err) => {
                    let err_notif = Notification::new()
                        .id::<AppUpdateNotification>()
                        .with_type(NotificationType::Error)
                        .placement(Anchor::TopRight)
                        .title("Update failed")
                        .message(err.to_string());
                    win.push_notification(err_notif, cx);
                }
            });
        })
        .detach();
    }
}
