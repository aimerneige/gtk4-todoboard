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
        .input-container {
            padding: 6px;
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
        .default_width(500)
        .default_height(660)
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

    // Full Width Input Box Card (GNOME HIG compliant)
    let entry = gtk::Entry::builder()
        .placeholder_text("添加新的待办事项，按 Enter 或点击右侧 + 确认...")
        .hexpand(true)
        .build();

    let add_button = gtk::Button::builder()
        .icon_name("list-add-symbolic")
        .css_classes(["suggested-action"])
        .tooltip_text("添加事项")
        .build();

    let input_box = gtk::Box::new(gtk::Orientation::Horizontal, 8);
    input_box.add_css_class("input-container");
    input_box.append(&entry);
    input_box.append(&add_button);

    let input_card = gtk::Frame::builder()
        .css_classes(["card"])
        .child(&input_box)
        .build();

    content_box.append(&input_card);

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
        let window_clone = window.clone();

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

            let edit_btn = gtk::Button::builder()
                .icon_name("document-edit-symbolic")
                .css_classes(["flat"])
                .valign(gtk::Align::Center)
                .tooltip_text("修改此条目")
                .build();

            let del_btn = gtk::Button::builder()
                .icon_name("user-trash-symbolic")
                .css_classes(["flat", "destructive-action"])
                .valign(gtk::Align::Center)
                .tooltip_text("删除此条目")
                .build();

            let actions_box = gtk::Box::new(gtk::Orientation::Horizontal, 4);
            actions_box.append(&edit_btn);
            actions_box.append(&del_btn);

            row.add_prefix(&check_btn);
            row.add_suffix(&actions_box);

            let item_id = item.id;

            // Checkbutton toggled handler
            let row_check = row.clone();
            let todos_toggle = todos.clone();
            let update_state_toggle = update_view_state.clone();

            check_btn.connect_toggled(move |btn: &gtk::CheckButton| {
                let is_active = btn.is_active();
                if is_active {
                    row_check.add_css_class("completed-row");
                } else {
                    row_check.remove_css_class("completed-row");
                }

                let mut list = todos_toggle.borrow_mut();
                if let Some(t) = list.iter_mut().find(|i| i.id == item_id) {
                    t.completed = is_active;
                }
                save_todos(&list);
                update_state_toggle();
            });

            // Edit button handler
            let row_edit = row.clone();
            let todos_edit = todos.clone();
            let parent_win = window_clone.clone();

            edit_btn.connect_clicked(move |_| {
                let current_title = row_edit.title().to_string();

                let dialog = gtk::Window::builder()
                    .title("修改待办事项")
                    .transient_for(&parent_win)
                    .modal(true)
                    .default_width(400)
                    .resizable(false)
                    .build();

                let dialog_header = adw::HeaderBar::new();
                dialog_header.set_show_end_title_buttons(true);

                let dialog_box = gtk::Box::new(gtk::Orientation::Vertical, 16);
                dialog_box.append(&dialog_header);

                let dialog_content = gtk::Box::new(gtk::Orientation::Vertical, 12);
                dialog_content.set_margin_top(8);
                dialog_content.set_margin_bottom(16);
                dialog_content.set_margin_start(16);
                dialog_content.set_margin_end(16);

                let edit_entry = gtk::Entry::builder()
                    .text(&current_title)
                    .hexpand(true)
                    .build();

                let save_btn = gtk::Button::builder()
                    .label("保存")
                    .css_classes(["suggested-action"])
                    .build();

                let cancel_btn = gtk::Button::builder()
                    .label("取消")
                    .build();

                let btn_box = gtk::Box::new(gtk::Orientation::Horizontal, 8);
                btn_box.set_halign(gtk::Align::End);
                btn_box.append(&cancel_btn);
                btn_box.append(&save_btn);

                dialog_content.append(&edit_entry);
                dialog_content.append(&btn_box);
                dialog_box.append(&dialog_content);

                dialog.set_child(Some(&dialog_box));

                // Save action
                let save_action = {
                    let edit_entry = edit_entry.clone();
                    let dialog = dialog.clone();
                    let row_edit = row_edit.clone();
                    let todos_edit = todos_edit.clone();

                    move || {
                        let new_text = edit_entry.text().trim().to_string();
                        if !new_text.is_empty() {
                            row_edit.set_title(&new_text);
                            let mut list = todos_edit.borrow_mut();
                            if let Some(t) = list.iter_mut().find(|i| i.id == item_id) {
                                t.title = new_text;
                            }
                            save_todos(&list);
                        }
                        dialog.close();
                    }
                };

                let save_action_entry = save_action.clone();
                edit_entry.connect_activate(move |_| {
                    save_action_entry();
                });

                let save_action_btn = save_action;
                save_btn.connect_clicked(move |_| {
                    save_action_btn();
                });

                let dialog_cancel = dialog.clone();
                cancel_btn.connect_clicked(move |_| {
                    dialog_cancel.close();
                });

                dialog.present();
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
