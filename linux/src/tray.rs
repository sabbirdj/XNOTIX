//! The icon next to the clock. GNOME shows it only with its AppIndicator extension, which Ubuntu brings along.

use crate::sys::{self, MenuItem, Message};
use ksni::blocking::{Handle, TrayMethods};
use ksni::menu::{CheckmarkItem, StandardItem};
use std::sync::mpsc::{self, Receiver};

/// What the icon says, and the items of its menu: the words, and whether there's a check mark.
#[derive(Clone, Default, PartialEq)]
struct Content {
    tip: String,
    items: Vec<(String, bool)>,
}

struct Icon {
    pictures: Vec<ksni::Icon>,
    content: Content,
}

impl ksni::Tray for Icon {
    fn id(&self) -> String {
        "xnotix".into()
    }

    fn title(&self) -> String {
        "XNOTIX".into()
    }

    fn icon_pixmap(&self) -> Vec<ksni::Icon> {
        self.pictures.clone()
    }

    fn tool_tip(&self) -> ksni::ToolTip {
        ksni::ToolTip { title: "XNOTIX".into(), description: self.content.tip.clone(), ..Default::default() }
    }

    fn activate(&mut self, _: i32, _: i32) {
        sys::send(Message::Show);
    }

    fn menu(&self) -> Vec<ksni::MenuItem<Self>> {
        let choose = |index: usize| Box::new(move |_: &mut Self| sys::send(Message::Tray(index)));
        let item = |(index, (words, checked)): (usize, &(String, bool))| {
            // One underline would mark a letter for the keyboard.
            let label = words.replace('_', "__");
            match label.as_str() {
                "" => ksni::MenuItem::Separator,
                // These can have a check mark, so they always have room for one.
                "Do not disturb" | "Keep on top" | "Lock position" => CheckmarkItem { label, checked: *checked, activate: choose(index), ..Default::default() }.into(),
                _ => StandardItem { label, activate: choose(index), ..Default::default() }.into(),
            }
        };
        self.content.items.iter().enumerate().map(item).collect()
    }

    fn watcher_offline(&self, _: ksni::OfflineReason) -> bool {
        true // The desktop starts again sometimes, and then the icon comes back.
    }
}

#[derive(Default)]
pub struct Tray {
    coming: Option<Receiver<Handle<Icon>>>,
    handle: Option<Handle<Icon>>,
    shown: Content,
}

impl Tray {
    /// The icon appears with the first words, as soon as the desktop is ready for it. That can take a while right
    /// after signing in.
    pub fn set(&mut self, tip: String, items: &[MenuItem]) {
        let content = Content { tip, items: items.iter().map(|i| (i.text.clone(), i.checked)).collect() };
        if self.coming.is_none() && self.handle.is_none() {
            // GNOME never asks again for a menu that was empty once.
            self.shown = content.clone();
            self.coming = Some(start(content));
            return;
        }
        if let Some(handle) = self.coming.as_ref().and_then(|coming| coming.try_recv().ok()) {
            (self.handle, self.coming) = (Some(handle), None);
        }
        let Some(handle) = &self.handle else { return };
        if content != self.shown {
            self.shown = content.clone();
            handle.update(|icon| icon.content = content);
        }
    }

    pub fn remove(&mut self) {
        if let Some(handle) = self.handle.take() {
            handle.shutdown().wait();
        }
    }
}

fn start(content: Content) -> Receiver<Handle<Icon>> {
    let (send, coming) = mpsc::channel();
    std::thread::spawn(move || {
        let pictures = [22, 24, 32, 48].map(|size| {
            let data = sys::icon_numbers(size).into_iter().flat_map(u32::to_be_bytes).collect();
            ksni::Icon { width: size as i32, height: size as i32, data }
        });
        let icon = Icon { pictures: pictures.into(), content };
        if let Ok(handle) = icon.assume_sni_available(true).spawn() {
            let _ = send.send(handle);
            sys::send(Message::TrayReady);
        }
    });
    coming
}
