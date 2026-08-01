use gtk4 as gtk;
use libadwaita as adw;
use gtk::gdk;

use adw::prelude::*;
use gtk::glib;

use serde::{Deserialize, Serialize};
use std::cell::RefCell;
use std::fs::{self, File};
use std::io::{Read, Write};
use std::path::PathBuf;
use std::rc::Rc;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TodoItem {
    pub id: u64,
    pub title: String,
    pub completed: bool,
}

fn get_storage_path() -> Option<PathBuf> {
    let mut path = dirs::config_dir()?;
    path.push("todoboard");
    if let Err(e) = fs::create_dir_all(&path) {
        eprintln!("Failed to create config directory: {}", e);
        return None;
    }
    path.push("todos.json");
    Some(path)
}

fn load_todos() -> Vec<TodoItem> {
    let Some(path) = get_storage_path() else {
        return Vec::new();
    };
    if !path.exists() {
        return Vec::new();
    }
    let Ok(mut file) = File::open(path) else {
        return Vec::new();
    };
    let mut content = String::new();
    if file.read_to_string(&mut content).is_err() {
        return Vec::new();
    }
    serde_json::from_str(&content).unwrap_or_default()
}

fn save_todos(items: &[TodoItem]) {
    let Some(path) = get_storage_path() else {
        return;
    };
    if let Ok(json) = serde_json::to_string_pretty(items) {
        if let Ok(mut file) = File::create(path) {
            let _ = file.write_all(json.as_bytes());
        }
    }
}

fn main() -> glib::ExitCode {
    let app = adw::Application::builder()
        .application_id("org.aimerneige.todoboard")
        .build();

    app.connect_startup(|_| {
        load_custom_css();
    });

    app.connect_activate(build_ui);
    app.run()
}

fn load_custom_css() {
    let provider = gtk::CssProvider::new();
    provider.load_from_data(
        "
        .completed-row {
            text-decoration: line-through;
            opacity: 0.55;
        }
        .input-card {
            padding: 4px;
        }
        ",
    );
    if let Some(display) = gdk::Display::default() {
        gtk::style_context_add_provider_for_display(
            &display,
            &provider,
            gtk::STYLE_PROVIDER_PRIORITY_APPLICATION,
        );
    }
}

fn build_ui(app: &adw::Application) {
    let todos = Rc::new(RefCell::new(load_todos()));
    let next_id = Rc::new(RefCell::new(
        todos.borrow().iter().map(|t| t.id).max().unwrap_or(0) + 1,
    ));

    let window = adw::ApplicationWindow::builder()
        .application(app)
        .title("极简 Todo")
        .default_width(480)
        .default_height(640)
        .build();

    let header_bar = adw::HeaderBar::new();

    let main_box = gtk::Box::new(gtk::Orientation::Vertical, 0);
    main_box.append(&header_bar);

    let clamp = adw::Clamp::builder()
        .maximum_size(540)
        .tightening_threshold(380)
        .build();

    let content_box = gtk::Box::new(gtk::Orientation::Vertical, 16);
    content_box.set_margin_top(16);
    content_box.set_margin_bottom(24);
    content_box.set_margin_start(16);
    content_box.set_margin_end(16);

    // Input Group
    let entry = gtk::Entry::builder()
        .placeholder_text("添加新的待办事项，按回车确认...")
        .hexpand(true)
        .build();

    let add_button = gtk::Button::builder()
        .icon_name("list-add-symbolic")
        .css_classes(["suggested-action"])
        .tooltip_text("添加事项")
        .build();

    let input_box = gtk::Box::new(gtk::Orientation::Horizontal, 8);
    input_box.append(&entry);
    input_box.append(&add_button);

    let input_row = adw::ActionRow::builder()
        .title("新事项")
        .build();
    input_row.add_suffix(&input_box);

    let input_group = adw::PreferencesGroup::new();
    input_group.add(&input_row);
    content_box.append(&input_group);

    // List Container
    let list_box = gtk::ListBox::builder()
        .css_classes(["boxed-list"])
        .selection_mode(gtk::SelectionMode::None)
        .build();

    let list_group = adw::PreferencesGroup::builder()
        .title("待办列表")
        .build();
    list_group.add(&list_box);

    // Status Page (Empty State)
    let status_page = adw::StatusPage::builder()
        .icon_name("checkbox-checked-symbolic")
        .title("所有事项已完成")
        .description("享用您的高效时光，或在上方添加新事项！")
        .build();

    let stack = gtk::Stack::new();
    stack.set_transition_type(gtk::StackTransitionType::Crossfade);
    stack.add_named(&status_page, Some("empty"));
    stack.add_named(&list_group, Some("list"));

    content_box.append(&stack);

    clamp.set_child(Some(&content_box));

    let scrolled = gtk::ScrolledWindow::builder()
        .hscrollbar_policy(gtk::PolicyType::Never)
        .vexpand(true)
        .child(&clamp)
        .build();

    main_box.append(&scrolled);
    window.set_content(Some(&main_box));

    // Refreshes list counter and empty state
    let update_view_state = {
        let stack = stack.clone();
        let list_group = list_group.clone();
        let todos = todos.clone();

        move || {
            let list = todos.borrow();
            let total = list.len();
            let completed = list.iter().filter(|i| i.completed).count();

            if total == 0 {
                stack.set_visible_child_name("empty");
            } else {
                stack.set_visible_child_name("list");
                list_group.set_title(&format!("待办列表 (已完成 {} / {})", completed, total));
            }
        }
    };

    // Function to append a row to list_box UI
    let render_item = {
        let list_box = list_box.clone();
        let todos = todos.clone();
        let update_view_state = update_view_state.clone();

        move |item: TodoItem| {
            let row = adw::ActionRow::builder()
                .title(&item.title)
                .build();

            if item.completed {
                row.add_css_class("completed-row");
            }

            let check_btn = gtk::CheckButton::builder()
                .active(item.completed)
                .valign(gtk::Align::Center)
                .build();

            let del_btn = gtk::Button::builder()
                .icon_name("user-trash-symbolic")
                .css_classes(["flat", "destructive-action"])
                .valign(gtk::Align::Center)
                .tooltip_text("删除条目")
                .build();

            row.add_prefix(&check_btn);
            row.add_suffix(&del_btn);

            let item_id = item.id;

            // Checkbutton toggled handler
            let row_clone = row.clone();
            let todos_toggle = todos.clone();
            let update_state_toggle = update_view_state.clone();

            check_btn.connect_toggled(move |btn: &gtk::CheckButton| {
                let is_active = btn.is_active();
                if is_active {
                    row_clone.add_css_class("completed-row");
                } else {
                    row_clone.remove_css_class("completed-row");
                }

                let mut list = todos_toggle.borrow_mut();
                if let Some(t) = list.iter_mut().find(|i| i.id == item_id) {
                    t.completed = is_active;
                }
                save_todos(&list);
                update_state_toggle();
            });

            // Delete button handler
            let list_box_del = list_box.clone();
            let row_del = row.clone();
            let todos_del = todos.clone();
            let update_state_del = update_view_state.clone();

            del_btn.connect_clicked(move |_| {
                list_box_del.remove(&row_del);
                let mut list = todos_del.borrow_mut();
                list.retain(|i| i.id != item_id);
                save_todos(&list);
                update_state_del();
            });

            list_box.append(&row);
        }
    };

    // Populate existing items
    for item in todos.borrow().iter().cloned() {
        render_item(item);
    }
    update_view_state();

    // Add item handler
    let add_item_action = {
        let entry = entry.clone();
        let todos = todos.clone();
        let next_id = next_id.clone();
        let render_item = render_item.clone();
        let update_view_state = update_view_state.clone();

        move || {
            let text = entry.text().trim().to_string();
            if text.is_empty() {
                return;
            }

            let id = *next_id.borrow();
            *next_id.borrow_mut() += 1;

            let item = TodoItem {
                id,
                title: text,
                completed: false,
            };

            todos.borrow_mut().push(item.clone());
            save_todos(&todos.borrow());

            render_item(item);
            entry.set_text("");
            update_view_state();
        }
    };

    let add_action_entry = add_item_action.clone();
    entry.connect_activate(move |_| {
        add_action_entry();
    });

    let add_action_btn = add_item_action;
    add_button.connect_clicked(move |_| {
        add_action_btn();
    });

    window.present();
}
