#[path = "../windows_details.rs"]
mod windows_details;

fn main() {
    windows_details::embed(&[("linxterm-smb", "LinXTerm file share bridge")], "");
}
