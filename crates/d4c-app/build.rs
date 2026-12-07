fn main() {
    // The exe's icon, shown by Explorer, the taskbar and the Start menu shortcut.
    embed_resource::compile("app.rc", embed_resource::NONE)
        .manifest_optional()
        .expect("embed icon");
}
