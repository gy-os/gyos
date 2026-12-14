use async_channel::Sender;
use gtk::{glib, prelude::*};
use system_tray::{
    client::{ActivateRequest, Client},
    item::{Status, StatusNotifierItem},
    menu::{MenuItem, MenuType},
};

pub fn attach(bar: &gtk::Box) {
    let icons = gtk::Box::new(gtk::Orientation::Horizontal, 3);
    icons.add_css_class("tray");
    bar.append(&icons);
    let (updates, rx) = async_channel::bounded(1);
    let (actions, requests) = async_channel::bounded(32);
    std::thread::spawn(move || {
        let runtime = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .expect("Tray runtime");
        runtime.block_on(async move{
            let client=match Client::new().await{
                Ok(client)=>client,
                Err(error)=>{eprintln!("System tray: {error}");return}
            };
            let mut events=client.subscribe();
            loop{
                // Coalesce bursts. The GTK thread reads the latest shared snapshot.
                let _=updates.try_send(client.items());
                tokio::select!{
                    event=events.recv()=>if matches!(event,Err(tokio::sync::broadcast::error::RecvError::Closed)){break},
                    request=requests.recv()=>{
                        let Ok(request)=request else{break};
                        if let Err(error)=client.activate(request).await{eprintln!("Tray action: {error}");}
                    }
                }
            }
        });
    });
    glib::spawn_future_local(async move {
        while let Ok(items) = rx.recv().await {
            let mut items: Vec<_> = items.lock().unwrap().clone().into_iter().collect();
            items.sort_by(|a, b| a.0.cmp(&b.0));
            while let Some(icon) = icons.first_child() {
                icons.remove(&icon);
            }
            for (address, (item, menu)) in items {
                if matches!(item.status, Status::Passive) {
                    continue;
                }
                let icon = image(&item);
                let title = item
                    .title
                    .as_deref()
                    .filter(|v| !v.is_empty())
                    .unwrap_or(&item.id);
                if let (Some(menu), Some(path)) = (menu, item.menu.as_deref()) {
                    let popover = gtk::Popover::new();
                    let list = gtk::Box::new(gtk::Orientation::Vertical, 2);
                    fill_menu(&list, &menu.submenus, &address, path, &actions, &popover, 0);
                    let scroll = gtk::ScrolledWindow::builder()
                        .min_content_width(245)
                        .max_content_height(360)
                        .propagate_natural_height(true)
                        .hscrollbar_policy(gtk::PolicyType::Never)
                        .child(&list)
                        .build();
                    popover.set_child(Some(&scroll));
                    let button = gtk::MenuButton::builder()
                        .tooltip_text(title)
                        .popover(&popover)
                        .direction(gtk::ArrowType::Up)
                        .build();
                    button.set_property("child", &icon);
                    icons.append(&button);
                } else {
                    let button = gtk::Button::builder()
                        .child(&icon)
                        .tooltip_text(title)
                        .build();
                    let actions = actions.clone();
                    button.connect_clicked(move |_| {
                        let _ = actions.try_send(ActivateRequest::Default {
                            address: address.clone(),
                            x: 0,
                            y: 0,
                        });
                    });
                    icons.append(&button);
                }
            }
        }
    });
}

fn image(item: &StatusNotifierItem) -> gtk::Image {
    let theme = gtk::IconTheme::for_display(&gtk::gdk::Display::default().unwrap());
    if let Some(name) = item
        .icon_name
        .as_deref()
        .filter(|name| theme.has_icon(name))
    {
        return gtk::Image::from_icon_name(name);
    }
    if let Some(pixmap) = item
        .icon_pixmap
        .iter()
        .flatten()
        .filter(|p| {
            (1..=512).contains(&p.width)
                && (1..=512).contains(&p.height)
                && p.pixels.len() == (p.width * p.height * 4) as usize
        })
        .min_by_key(|p| p.width.abs_diff(22))
    {
        let bytes = glib::Bytes::from_owned(pixmap.pixels.clone());
        let texture = gtk::gdk::MemoryTexture::new(
            pixmap.width,
            pixmap.height,
            gtk::gdk::MemoryFormat::A8r8g8b8,
            &bytes,
            pixmap.width as usize * 4,
        );
        return gtk::Image::from_paintable(Some(&texture));
    }
    gtk::Image::from_icon_name("application-x-executable-symbolic")
}

fn fill_menu(
    list: &gtk::Box,
    items: &[MenuItem],
    address: &str,
    path: &str,
    actions: &Sender<ActivateRequest>,
    popover: &gtk::Popover,
    depth: u8,
) {
    if depth > 6 {
        return;
    }
    for item in items.iter().filter(|i| i.visible) {
        if matches!(item.menu_type, MenuType::Separator) {
            list.append(&gtk::Separator::new(gtk::Orientation::Horizontal));
            continue;
        }
        let Some(label) = item.label.as_deref() else {
            continue;
        };
        if !item.submenu.is_empty() {
            let nested = gtk::Box::new(gtk::Orientation::Vertical, 2);
            nested.set_margin_start(10);
            fill_menu(
                &nested,
                &item.submenu,
                address,
                path,
                actions,
                popover,
                depth + 1,
            );
            list.append(
                &gtk::Expander::builder()
                    .label(label)
                    .use_underline(true)
                    .sensitive(item.enabled)
                    .child(&nested)
                    .build(),
            );
        } else {
            let button = gtk::Button::with_mnemonic(label);
            button.set_sensitive(item.enabled);
            let actions = actions.clone();
            let popup = popover.downgrade();
            let (address, path, id) = (address.to_owned(), path.to_owned(), item.id);
            button.connect_clicked(move |_| {
                if let Some(p) = popup.upgrade() {
                    p.popdown();
                }
                let _ = actions.try_send(ActivateRequest::MenuItem {
                    address: address.clone(),
                    menu_path: path.clone(),
                    submenu_id: id,
                });
            });
            list.append(&button);
        }
    }
}
