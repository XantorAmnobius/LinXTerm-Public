#[path = "../windows_details.rs"]
mod windows_details;

fn main() {
    // The setup program is `linxterm-setup` with the package appended, so it carries the same.
    windows_details::embed(
        &[
            ("linxterm-cli", "LinXTerm adapter for AI apps"),
            ("linxterm-mcp-launcher", "LinXTerm adapter launcher"),
            ("linxterm-gui-launcher", "LinXTerm launcher"),
            ("linxterm-setup", "LinXTerm setup"),
        ],
        "",
    );
}
