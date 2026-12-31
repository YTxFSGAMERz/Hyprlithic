use super::*;

#[test]
fn uri_list_parsing_handles_comments_crlf_and_percent_encoding() {
    let payload = "# dropped from nautilus\r\nfile:///home/user/My%20Photo.png\r\nfile://localhost/tmp/docs/\r\n\r\n";
    let parsed = parse_uri_list(payload);
    assert_eq!(
        parsed,
        vec![
            "/home/user/My Photo.png".to_string(),
            "/tmp/docs/".to_string()
        ]
    );
}

#[test]
fn shelf_pin_remove_clear_autohide_and_drag_out() {
    let mut shelf = DropShelfState::default();
    let added = shelf.add_uri_list("file:///tmp/a.png\nfile:///tmp/a.png\nfile:///tmp/dir/\n");
    assert_eq!(added, 2);
    assert!(shelf.open);
    assert!(shelf.items[0].is_image);
    assert!(shelf.items[1].is_dir);

    assert_eq!(shelf.toggle_pin("/tmp/a.png"), Some(true));
    assert!(!shelf.remove_item("/tmp/a.png", false));
    shelf.clear(true);
    assert_eq!(shelf.items.len(), 1);

    assert_eq!(
        shelf.drag_out_item("/tmp/a.png"),
        Some(DropShelfAction::BeginDragOut {
            uri_list: "file:///tmp/a.png".into()
        })
    );

    assert!(shelf.toggle_auto_hide());
    shelf.clear(false);
    assert!(!shelf.open);
}
